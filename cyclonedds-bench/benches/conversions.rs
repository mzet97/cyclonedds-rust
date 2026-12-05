//! Rust <-> native conversion (`write_to_native` / `clone_out`) without DDS.
//!
//! Measures the path the public API uses to convert a Rust sample into the
//! wire layout (`DdsType::Native`) and back. No participant, no domain, no
//! discovery: deterministic enough to be a regression gate, unlike
//! `latency`/`throughput`/`ipc_comparison`.
//!
//! Covers the three shapes that cost allocations: `String` (one `DdsString`
//! per field), `Vec<u8>` (`DdsSequence::from_slice`) and a nested composite.

use criterion::{black_box, criterion_group, criterion_main, Criterion};
use cyclonedds::write_arena::WriteArena;
use cyclonedds::{DdsNativeValue, DdsType, DdsTypeDerive};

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

/// `to_native_value`: the conversion alone, without the `WriteArena` `Box`.
fn bench_to_native<T: DdsNativeValue>(c: &mut Criterion, name: &str, sample: T) {
    let mut group = c.benchmark_group(format!("conversions/{name}"));
    group.bench_function("to_native_value", |b| {
        b.iter(|| {
            let mut arena = WriteArena::new();
            let native = black_box(&sample).to_native_value(&mut arena).unwrap();
            black_box(native);
        })
    });
    group.finish();
}

/// `write_to_native`: the writer's real path (conversion plus `arena.hold`).
fn bench_write_to_native<T: DdsType>(c: &mut Criterion, name: &str, sample: T) {
    let mut group = c.benchmark_group(format!("conversions/{name}"));
    group.bench_function("write_to_native", |b| {
        b.iter(|| {
            let mut arena = WriteArena::new();
            let ptr = black_box(&sample).write_to_native(&mut arena).unwrap();
            black_box(ptr);
        })
    });
    group.finish();
}

/// `clone_out`: reading an already populated native sample.
fn bench_clone_out<T: DdsType>(c: &mut Criterion, name: &str, sample: T) {
    let mut arena = WriteArena::new();
    let ptr = sample.write_to_native(&mut arena).unwrap();

    let mut group = c.benchmark_group(format!("conversions/{name}"));
    group.bench_function("clone_out", |b| {
        b.iter(|| {
            // SAFETY: `ptr` points to a valid native `T` sample built by
            // `write_to_native` above and kept alive by `arena`, which outlives
            // this closure. `clone_out` is the documented contract for reading
            // that buffer.
            let out = unsafe { T::clone_out(black_box(ptr as *const T)) }.unwrap();
            black_box(out);
        })
    });
    group.finish();
}

fn conversions(c: &mut Criterion) {
    bench_to_native(c, "strings4", strings4());
    bench_write_to_native(c, "strings4", strings4());
    bench_clone_out(c, "strings4", strings4());

    bench_to_native(c, "bytes1k", bytes1k());
    bench_write_to_native(c, "bytes1k", bytes1k());
    bench_clone_out(c, "bytes1k", bytes1k());

    bench_to_native(c, "nested", nested());
    bench_write_to_native(c, "nested", nested());
    bench_clone_out(c, "nested", nested());
}

criterion_group!(benches, conversions);
criterion_main!(benches);
