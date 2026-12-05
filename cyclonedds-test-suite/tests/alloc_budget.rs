//! Allocation budget gate for the Rust <-> native conversion paths.
//!
//! Counts allocations made by the Rust global allocator in a closed loop and
//! compares them against a per-iteration budget. Unlike time, an allocation
//! count does not depend on hardware or machine load, which makes this the
//! most stable regression gate in the project.
//!
//! What this gate can see: only allocations made through the Rust global
//! allocator (`CString`, `Vec`, the `WriteArena` `Box`, the `String` from
//! `to_string_lossy`, the `ops()`/`keys()` `Vec`s of the CDR descriptor).
//! CycloneDDS's internal allocations (`dds_string_dup`, `DdsSequence`, via
//! `ddsrt_malloc`) go through C `malloc` and do NOT show up here -- those are
//! covered by the timing gate (`cdr` + `conversions`).
//!
//! The measurement takes the minimum across several batches so that
//! allocations from other tests running in parallel in the same binary do not
//! contaminate it.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

use cyclonedds::write_arena::WriteArena;
use cyclonedds::{CdrEncoding, CdrSerializer, DdsNativeValue, DdsType, DdsTypeDerive};

struct Counting;

static ALLOCS: AtomicUsize = AtomicUsize::new(0);

// SAFETY: the `GlobalAlloc` contract is delegated entirely to `System`; the
// only extra effect is an atomic counter, which touches neither the returned
// pointer nor the layout.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        // SAFETY: same delegation to `System`, with the received layout.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` and `layout` came from `alloc`/`realloc` of this allocator.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        // SAFETY: same as `dealloc`, with the new size.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

#[derive(DdsTypeDerive, Clone)]
#[allow(dead_code)]
struct Strings4 {
    a: String,
    b: String,
    c: String,
    d: String,
}

#[derive(DdsTypeDerive, Clone)]
#[allow(dead_code)]
struct Bytes1K {
    id: u32,
    payload: Vec<u8>,
}

#[derive(DdsTypeDerive, Clone)]
#[allow(dead_code)]
struct Nested {
    id: u32,
    inner: Strings4,
    blob: Vec<u8>,
}

fn strings4() -> Strings4 {
    Strings4 {
        a: "alpha".to_string(),
        b: "bravo".to_string(),
        c: "charlie".to_string(),
        d: "delta".to_string(),
    }
}

fn bytes1k() -> Bytes1K {
    Bytes1K {
        id: 7,
        payload: vec![0xA5u8; 1024],
    }
}

fn nested() -> Nested {
    Nested {
        id: 11,
        inner: strings4(),
        blob: vec![0x5Au8; 256],
    }
}

/// Allocations per iteration: minimum across batches, to ignore noise from
/// other tests in the same binary.
fn allocs_per_iter<F: FnMut()>(mut f: F) -> usize {
    const BATCHES: usize = 5;
    const ITERS: usize = 200;

    for _ in 0..ITERS {
        f();
    }

    let mut best = usize::MAX;
    for _ in 0..BATCHES {
        let before = ALLOCS.load(Ordering::Relaxed);
        for _ in 0..ITERS {
            f();
        }
        let per = (ALLOCS.load(Ordering::Relaxed) - before) / ITERS;
        best = best.min(per);
    }
    best
}

fn assert_budget(label: &str, measured: usize, budget: usize) {
    eprintln!("{label}: {measured} allocations/iteration (budget {budget})");
    assert!(
        measured <= budget,
        "{label}: {measured} allocations per iteration, budget {budget}"
    );
}

#[test]
fn to_native_value_stays_within_budget() {
    let s = strings4();
    let measured = allocs_per_iter(|| {
        let mut arena = WriteArena::new();
        let native = s.to_native_value(&mut arena).unwrap();
        std::hint::black_box(native);
    });
    // Zero: `DdsString::new` no longer allocates a `CString` per field.
    assert_budget("to_native_value/strings4", measured, 0);

    let b = bytes1k();
    let measured = allocs_per_iter(|| {
        let mut arena = WriteArena::new();
        let native = b.to_native_value(&mut arena).unwrap();
        std::hint::black_box(native);
    });
    assert_budget("to_native_value/bytes1k", measured, 0);
}

#[test]
fn write_to_native_stays_within_budget() {
    let s = strings4();
    let measured = allocs_per_iter(|| {
        let mut arena = WriteArena::new();
        let ptr = s.write_to_native(&mut arena).unwrap();
        std::hint::black_box(ptr);
    });
    // 2 = the `WriteArena::hold` `Box` plus the first `push` into its `Vec`.
    assert_budget("write_to_native/strings4", measured, 2);

    let n = nested();
    let measured = allocs_per_iter(|| {
        let mut arena = WriteArena::new();
        let ptr = n.write_to_native(&mut arena).unwrap();
        std::hint::black_box(ptr);
    });
    assert_budget("write_to_native/nested", measured, 2);
}

#[test]
fn clone_out_stays_within_budget() {
    let s = strings4();
    let mut arena = WriteArena::new();
    let ptr = s.write_to_native(&mut arena).unwrap();
    let measured = allocs_per_iter(|| {
        // SAFETY: `ptr` points to a valid native `Strings4` sample built by
        // `write_to_native` and kept alive by `arena`, which outlives this
        // closure. `clone_out` is the documented contract for reading it.
        let out = unsafe { Strings4::clone_out(ptr as *const Strings4) }.unwrap();
        std::hint::black_box(out);
    });
    // 4 = one `String` per field, through `to_string_lossy`.
    assert_budget("clone_out/strings4", measured, 4);
}

#[test]
fn cdr_serialize_stays_within_budget() {
    let s = strings4();
    let measured = allocs_per_iter(|| {
        let bytes = CdrSerializer::serialize(&s, CdrEncoding::Xcdr1).unwrap();
        std::hint::black_box(bytes);
    });
    // 3 = the `WriteArena` `Box` + `Vec` plus the output `Vec`. The CDR
    // descriptor is cached per type, so it no longer allocates
    // `ops`/`keys`/`CString` per call -- without the cache this was 14.
    assert_budget("cdr_serialize/strings4", measured, 3);
}
