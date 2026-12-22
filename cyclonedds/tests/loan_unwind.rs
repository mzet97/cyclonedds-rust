//! A loan taken by `dds_read`/`dds_take` goes back to CycloneDDS even when
//! `clone_out` panics.
//!
//! `read()`/`take()`, `read_next()`/`take_next()` and the `r#async` drains
//! convert every sample with `T::clone_out` -- user code for any manual
//! `impl DdsType` -- between the read and the return of the loan. A panic
//! there used to skip the return, and the batch stayed in the reader's loan
//! pool (`rd->m_loans`) until the reader was deleted (`dds_loan_pool_free` in
//! `dds_reader_delete`).
//!
//! The test measures RSS. `dds_heap_loan` allocates `sizeof_type` per loaned
//! sample, so each sample of the type below is a 64 KiB loan: one leak per read
//! is 64 to 125 MiB of growth per phase, against a few MiB of noise when the
//! loan is returned.
//!
//! Noise that is not the loan's: returning a loan parks it in a cache the
//! reader keeps until its next read completes (`m_heap_loan_cache`), so a
//! batch of 256 is 16 MiB sitting there; and once CycloneDDS frees the loans,
//! the allocator may keep the block -- on Linux glibc holds the 16 MiB of
//! 64 KiB buffers as a free hole under the one loan still checked out, where
//! the NT heap gives most of it back. Every destructive phase leaves its first
//! batch out of the measurement, as the warm-up reads of phase 1 do.

use cyclonedds::*;
use futures_util::StreamExt;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const DOMAIN: u32 = 0;

/// Size of one sample -- and so of one loan.
const PAYLOAD: usize = 64 * 1024;
/// Calls to `read()`: 2 000 x 64 KiB = 125 MiB if every one leaks.
const READS: usize = 2_000;
/// Samples per destructive phase (`*_next`, the drains): 1 024 x 64 KiB =
/// 64 MiB if every one leaks.
const QUEUED: usize = 1_024;
/// Samples stacked at a time. The arrival probe, `peek()`, returns at most 256
/// samples per call -- the largest batch it can confirm.
const BATCH: usize = 256;
/// Measured batches in phase 4. Its first batch stays out of the measurement:
/// returning a loan parks it in the loan cache CycloneDDS keeps on the reader
/// until the next read completes (`m_heap_loan_cache`), and at 64 KiB per
/// sample that cache is 16 MiB.
const MEASURED_BATCHES: usize = QUEUED / BATCH - 1;
/// Tolerated RSS growth per phase. A leak gives 64 MiB or more.
const RSS_SLACK: u64 = 16 * 1024 * 1024;

/// A 64 KiB sample whose conversion to Rust always panics.
///
/// The panic message is what the filtered hook below recognises.
///
/// `adr_bst` (a bounded string): on the wire the sample is an empty string of
/// a few bytes, but the buffer CycloneDDS loans has the size of the type.
#[repr(C)]
struct Big {
    payload: [u8; PAYLOAD],
}

unsafe impl DdsType for Big {
    type Native = Self;

    fn type_name() -> &'static str {
        "Big"
    }

    fn ops() -> Vec<u32> {
        let mut ops = Vec::new();
        ops.extend(adr_bst(0, PAYLOAD as u32));
        ops
    }

    unsafe fn clone_out(_ptr: *const Self) -> DdsResult<Self> {
        panic!("{CLONE_OUT_PANIC}")
    }
}

const CLONE_OUT_PANIC: &str = "test clone_out";

type PanicHook = Box<dyn Fn(&std::panic::PanicHookInfo<'_>) + Sync + Send>;

/// While it exists, the process panic hook ignores the `clone_out` panics --
/// there are thousands and they are expected -- and forwards every other
/// panic to the previous hook, so that an assertion failing in the middle of
/// the phases does not lose its message.
struct SilenceCloneOutPanics {
    previous: Arc<PanicHook>,
}

impl SilenceCloneOutPanics {
    fn install() -> Self {
        let previous = Arc::new(std::panic::take_hook());
        let forward = Arc::clone(&previous);
        std::panic::set_hook(Box::new(move |info| {
            let payload = info.payload();
            let expected = payload
                .downcast_ref::<&str>()
                .copied()
                .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
                == Some(CLONE_OUT_PANIC);
            if !expected {
                forward(info);
            }
        }));
        Self { previous }
    }
}

impl Drop for SilenceCloneOutPanics {
    fn drop(&mut self) {
        // Swapping the hook from inside a panic is not allowed; in that case
        // the filtered hook stays, and it already forwards what is not
        // expected.
        if std::thread::panicking() {
            return;
        }
        let previous = Arc::clone(&self.previous);
        let _ = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| previous(info)));
    }
}

/// Resident set size of the process in bytes; `None` where it cannot be read.
fn rss_bytes() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        // `/proc/self/statm`: "total resident ...", in pages.
        let statm = std::fs::read_to_string("/proc/self/statm").ok()?;
        let resident: u64 = statm.split_whitespace().nth(1)?.parse().ok()?;
        extern "C" {
            fn sysconf(name: i32) -> i64;
        }
        // `_SC_PAGESIZE` on glibc and musl.
        const SC_PAGESIZE: i32 = 30;
        let page = unsafe { sysconf(SC_PAGESIZE) };
        (page > 0).then(|| resident * page as u64)
    }
    #[cfg(windows)]
    {
        #[repr(C)]
        struct Counters {
            cb: u32,
            page_faults: u32,
            peak_working_set: usize,
            working_set: usize,
            quota_peak_paged: usize,
            quota_paged: usize,
            quota_peak_non_paged: usize,
            quota_non_paged: usize,
            pagefile: usize,
            peak_pagefile: usize,
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentProcess() -> *mut core::ffi::c_void;
            fn K32GetProcessMemoryInfo(
                process: *mut core::ffi::c_void,
                counters: *mut Counters,
                cb: u32,
            ) -> i32;
        }
        let mut counters = Counters {
            cb: std::mem::size_of::<Counters>() as u32,
            page_faults: 0,
            peak_working_set: 0,
            working_set: 0,
            quota_peak_paged: 0,
            quota_paged: 0,
            quota_peak_non_paged: 0,
            quota_non_paged: 0,
            pagefile: 0,
            peak_pagefile: 0,
        };
        let ok =
            unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb) };
        (ok != 0).then_some(counters.working_set as u64)
    }
    #[cfg(target_os = "macos")]
    {
        // `getrusage(RUSAGE_SELF)`: `ru_maxrss` comes in bytes and is the
        // peak, not the current value -- good enough because the measurement
        // is of growth.
        #[repr(C)]
        struct Rusage {
            utime: [i64; 2],
            stime: [i64; 2],
            maxrss: i64,
            // Room for the rest of the struct, well more than it needs, so
            // that the libc does not write past the buffer.
            rest: [u64; 32],
        }
        #[link(name = "c")]
        extern "C" {
            fn getrusage(who: i32, usage: *mut Rusage) -> i32;
        }
        const RUSAGE_SELF: i32 = 0;
        let mut usage = Rusage {
            utime: [0; 2],
            stime: [i64::default(); 2],
            maxrss: 0,
            rest: [0; 32],
        };
        let rc = unsafe { getrusage(RUSAGE_SELF, &mut usage) };
        (rc == 0).then_some(usage.maxrss.max(0) as u64)
    }
    #[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
    {
        None
    }
}

/// Runs `f` and tells whether it panicked.
fn panics<R>(f: impl FnOnce() -> R) -> bool {
    catch_unwind(AssertUnwindSafe(f)).is_err()
}

/// Waits for `cond` to become true; panics if it does not within 10 s.
fn wait_for(what: &str, mut cond: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !cond() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Empties the reader's history and stacks `n` samples that are not read yet
/// (`n <= BATCH`).
///
/// The arrival probe is `peek()`: it does not go through `clone_out` and,
/// unlike `read_cdr`, does not mark the samples as read -- `*_next` only
/// returns the ones not read yet.
fn stack_unread(writer: &DataWriter<Big>, reader: &DataReader<Big>, n: usize) {
    assert!(
        n <= BATCH,
        "the arrival probe cannot confirm more than {BATCH}"
    );
    while !reader.take_cdr().unwrap().is_empty() {}
    let sample = Big {
        payload: [0; PAYLOAD],
    };
    for _ in 0..n {
        writer.write(&sample).unwrap();
    }
    wait_for("the samples to reach the reader", || {
        reader.peek().unwrap().len() >= n
    });
}

/// Growth of RSS across a phase of calls that must panic.
struct Growth {
    before: Option<u64>,
    all_panicked: bool,
}

impl Growth {
    fn start() -> Self {
        Self {
            before: rss_bytes(),
            all_panicked: true,
        }
    }

    fn expect_panic<R>(&mut self, f: impl FnOnce() -> R) {
        self.all_panicked &= panics(f);
    }

    fn finish(self) -> (u64, bool) {
        let grown = match (self.before, rss_bytes()) {
            (Some(a), Some(b)) => b.saturating_sub(a),
            _ => 0,
        };
        (grown, self.all_panicked)
    }
}

/// A `*_next` phase: one batch out of the measurement, then the measured
/// ones. Returns the growth of the measured batches and whether every
/// measured call panicked.
///
/// The first batch is a warm-up for the same reason as in phase 4: the probe
/// of `stack_unread` stacks BATCH loans, and the first `next` after it makes
/// CycloneDDS free all but the one it hands out. glibc keeps those as a free
/// block under that loan -- 16 MiB with 64 KiB samples -- until the process
/// ends or `malloc_trim` runs; the batches that follow reuse the block.
fn next_phase<R>(
    writer: &DataWriter<Big>,
    reader: &DataReader<Big>,
    next: impl Fn() -> R,
) -> (u64, bool) {
    stack_unread(writer, reader, BATCH);
    for _ in 0..BATCH {
        let _ = panics(&next);
    }
    let mut growth = Growth::start();
    for _ in 0..QUEUED / BATCH {
        stack_unread(writer, reader, BATCH);
        for _ in 0..BATCH {
            growth.expect_panic(&next);
        }
    }
    growth.finish()
}

#[test]
fn clone_out_panic_returns_the_loan() {
    let participant = DomainParticipant::new(DOMAIN).unwrap();
    let publisher = Publisher::new(&participant).unwrap();
    let subscriber = Subscriber::new(&participant).unwrap();
    let topic_name = format!(
        "loan_unwind_big_{}_{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let topic = participant.create_topic::<Big>(&topic_name).unwrap();

    // Reliable on both sides, with a history of QUEUED: what is written
    // before a destructive phase has to be whole in the reader when it
    // starts.
    let qos = QosBuilder::new()
        .reliable()
        .keep_last(QUEUED as i32)
        .build()
        .unwrap();
    let writer = DataWriter::with_qos(&publisher, &topic, Some(&qos)).unwrap();
    let reader = DataReader::with_qos(&subscriber, &topic, Some(&qos)).unwrap();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();

    // Volatile: what is written before the match goes nowhere.
    wait_for("writer and reader to match", || {
        reader
            .matched_publications()
            .map(|matched| !matched.is_empty())
            .unwrap_or(false)
    });

    let _silence = SilenceCloneOutPanics::install();

    let sample = Big {
        payload: [0; PAYLOAD],
    };
    let mut phases: Vec<(&str, (u64, bool))> = Vec::new();

    // 1. `read()`: the sample stays in the history and every read takes a
    //    new loan. Warm-up before measuring -- the first reads bring growth
    //    that is not the loan's.
    writer.write(&sample).unwrap();
    wait_for("the sample to reach the reader", || {
        !reader.peek().unwrap().is_empty()
    });
    for _ in 0..50 {
        let _ = panics(|| reader.read());
    }
    let mut growth = Growth::start();
    for _ in 0..READS {
        growth.expect_panic(|| reader.read());
    }
    phases.push(("read", growth.finish()));

    // 2. `read_next()`: marks one sample per call as read.
    phases.push((
        "read_next",
        next_phase(&writer, &reader, || reader.read_next()),
    ));

    // 3. `take_next()`: removes one sample per call from the history.
    phases.push((
        "take_next",
        next_phase(&writer, &reader, || reader.take_next()),
    ));

    // 4. `take_async()`: batch of up to 256 samples, with the buffers on the
    //    stack. The first batch fills the loan cache and is not measured.
    stack_unread(&writer, &reader, BATCH);
    assert!(
        panics(|| runtime.block_on(reader.take_async())),
        "take_async did not panic"
    );
    let mut growth = Growth::start();
    for _ in 0..MEASURED_BATCHES {
        stack_unread(&writer, &reader, BATCH);
        growth.expect_panic(|| runtime.block_on(reader.take_async()));
    }
    phases.push(("take_async", growth.finish()));

    // 5. `take_aiter_batch(QUEUED)`: a batch larger than 256, with the
    //    buffers on the heap, with the loan cache already full from phase 4.
    //    The probe of `stack_unread` clears the "data available" status that
    //    the stream's waitset watches; one extra sample lights it again.
    let mut growth = Growth::start();
    for _ in 0..QUEUED / BATCH {
        stack_unread(&writer, &reader, BATCH);
        writer.write(&sample).unwrap();
        growth.expect_panic(|| {
            let mut stream = Box::pin(reader.take_aiter_batch(QUEUED));
            runtime.block_on(stream.next())
        });
    }
    phases.push(("take_aiter_batch", growth.finish()));

    drop(_silence);
    drop(runtime);
    // After the panics the reader is still usable.
    while !reader.take_cdr().unwrap().is_empty() {}

    let measurable = rss_bytes().is_some();
    let mut problems = Vec::new();
    for (name, (grown, all)) in &phases {
        eprintln!("loan_unwind {name}: RSS {grown} bytes");
        if !all {
            problems.push(format!(
                "{name}: some call did not panic -- did `clone_out` stop failing?"
            ));
        }
        if measurable && *grown >= RSS_SLACK {
            problems.push(format!(
                "{name}: RSS grew {grown} bytes -- the loan did not go back to CycloneDDS"
            ));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("; "));
}
