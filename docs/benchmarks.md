# Benchmarks

The `cyclonedds-bench` crate contains Criterion-based benchmarks for measuring DDS performance.

## Running benchmarks

```bash
# All benchmarks
cargo bench -p cyclonedds-bench

# Specific benchmark
cargo bench -p cyclonedds-bench --bench latency
cargo bench -p cyclonedds-bench --bench throughput
cargo bench -p cyclonedds-bench --bench cdr
cargo bench -p cyclonedds-bench --bench ipc_comparison

# Convenience script
cd scripts && bash bench_compare.sh
```

## Available benchmarks

### `latency`

Measures round-trip latency for different payload sizes:

| Payload | Description |
|---------|-------------|
| 64 B    | Small control message |
| 1 KB    | Typical telemetry |
| 16 KB   | Large payload (e.g., image chunk) |

Results are reported as time per round-trip (write + read).

### `throughput`

Measures messages-per-second for 1 KB payloads with different batch sizes.

### `cdr`

Measures CDR serialization/deserialization performance for various types.

### `ipc_comparison`

Compares DDS round-trip latency against `std::sync::mpsc` channel latency.

## Benchmark report

After running, open the HTML report:

```bash
# Linux / macOS
open target/criterion/report/index.html

# Windows
start target/criterion/report/index.html
```

## Cross-implementation comparison (FastDDS / OpenDDS)

Full cross-implementation benchmarks require external C++ harnesses.

### Planned harness structure

```
cyclonedds-bench/external/
  fastdds/
    CMakeLists.txt
    latency_pub.cpp
    latency_sub.cpp
  opendds/
    CMakeLists.txt
    latency_pub.cpp
    latency_sub.cpp
```

### Metrics to collect

| Metric | Description |
|--------|-------------|
| p50 latency | Median round-trip time |
| p99 latency | 99th percentile round-trip time |
| p999 latency | 99.9th percentile round-trip time |
| Throughput | Messages per second |
| CPU usage | % CPU during test |

### Running a comparison

1. Build the external harnesses (see `external/README.md`)
2. Start the subscriber harness for each implementation
3. Run the publisher harness and collect results
4. Run `scripts/bench_compare.sh` to collect cyclonedds-rust results
5. Compare the output files manually or with a plotting script

## Configuration comparison

You can also compare different CycloneDDS configurations:

```bash
# SHM (Iceoryx) transport
CYCLONEDDS_URI=file://cyclonedds-shm.xml cargo bench -p cyclonedds-bench --bench latency

# UDP only
CYCLONEDDS_URI=file://cyclonedds-udp.xml cargo bench -p cyclonedds-bench --bench latency
```

## Notes

- Benchmarks run in-process by default (publisher and subscriber in the same process).
- For true inter-process measurements, use separate processes or the external harness approach.
- Results vary significantly based on hardware, OS scheduler, and network configuration.
- Always run benchmarks on a quiet machine with CPU frequency scaling disabled for reproducible results.

## Measured results (2026-12-05)

Environment: Linux 6.12 (Bazzite), 24 cores, rustc 1.99.1, CycloneDDS 11.0.1
built from `cyclonedds-src`, `CYCLONEDDS_URI` pinning the `lo` interface, local
btrfs disk. Times are criterion means, in nanoseconds.

### Baseline and run-to-run variance

Three consecutive runs per bench on the same host, before any optimisation.
`max/min` is the ratio between the highest and lowest mean; it is what sets the
tolerance of the timing gate.

| Bench | run1 | run2 | run3 | max/min |
|---|---:|---:|---:|---:|
| `cdr_serialize_point` | 182.17 | 186.88 | 181.40 | 1.030 |
| `cdr_serialize_pose` | 438.12 | 465.51 | 458.75 | 1.063 |
| `cdr_serialize_message` | 215.77 | 224.95 | 236.90 | 1.098 |
| `cdr_serialize_to_buffer_point` | 173.58 | 173.19 | 173.59 | 1.002 |
| `cdr_serialize_to_buffer_pose` | 425.89 | 439.87 | 416.29 | 1.057 |
| `cdr_serialize_to_buffer_message` | 222.52 | 223.37 | 218.93 | 1.020 |
| `cdr_deserialize_point` | 166.74 | 173.69 | 173.63 | 1.042 |
| `cdr_deserialize_pose` | 486.82 | 522.60 | 472.63 | 1.106 |
| `cdr_deserialize_message` | 215.36 | 215.26 | 217.03 | 1.008 |
| `cdr_roundtrip_point` | 350.81 | 356.36 | 351.40 | 1.016 |
| `pod_memcpy_point` (control) | 0.99 | 0.99 | 0.99 | 1.004 |
| `latency/64b` | 1188.66 | 1205.57 | 1272.30 | 1.070 |
| `latency/1kb` | 1413.55 | 1433.01 | 1422.19 | 1.014 |
| `latency/16kb` | 3398.09 | 3516.00 | 3666.43 | 1.079 |
| `dds_roundtrip_latency_64b` | 730.98 | 766.72 | 768.64 | 1.052 |
| `std_channel_roundtrip_latency_64b` | 16.96 | 17.16 | 17.93 | 1.057 |
| `take/sync` | 777.87 | 752.27 | 736.85 | 1.056 |
| `take/async` | 896.55 | 872.19 | 896.29 | 1.028 |
| `config/reliability/latency/best_effort` | 1368.86 | 1313.01 | 1316.03 | 1.043 |
| `config/reliability/latency/reliable` | 1383.30 | 1329.13 | 1339.23 | 1.041 |

Worst case is `cdr_deserialize_pose` at 10.6%, which is why the timing gate
uses a 15% tolerance.

### What the profile showed

`kernel.perf_event_paranoid` is 2 on the measuring host and no root access was
available, so sampling profilers (`samply`, `perf`) could not run. Cost was
attributed with deterministic micro-timing of each public part of the path,
plus `dhat` allocation counts:

| Part (20k iterations, ns) | Point | Pose | Strings4 | Bytes1K |
|---|---:|---:|---:|---:|
| `ops()` | 78.3 | 329.7 | 102.8 | 50.8 |
| `keys()` | 0.9 | 0.7 | 0.6 | 0.6 |
| `to_native_value()` | 3.1 | 3.0 | 118.9 | 18.3 |
| `write_to_native()` | 26.5 | 27.0 | 150.0 | 44.2 |
| `serialize()` | 210.9 | 475.5 | 419.4 | 218.4 |
| `deserialize()` | 222.7 | 544.8 | 377.6 | 205.6 |

`ops()` alone was 69% of `serialize()` for `Pose` and 37% for `Point`: the CDR
stream descriptor was being rebuilt on every call.

### Optimisations and their effect

1. Cache the CDR stream descriptor per type (`cyclonedds/src/serialization.rs`).
2. Build the NUL-terminated buffer for `DdsString::new` on the stack instead of
   allocating a `CString` (`cyclonedds/src/string.rs`).

| Bench | baseline | after both | speedup |
|---|---:|---:|---:|
| `cdr_serialize_pose` | 438.1 | 106.3 | 4.12x |
| `cdr_serialize_to_buffer_pose` | 425.9 | 117.3 | 3.63x |
| `cdr_deserialize_pose` | 486.8 | 155.3 | 3.14x |
| `cdr_serialize_point` | 182.2 | 80.3 | 2.27x |
| `cdr_deserialize_point` | 166.7 | 80.4 | 2.07x |
| `cdr_deserialize_message` | 215.4 | 107.4 | 2.01x |
| `cdr_serialize_message` | 215.8 | 109.5 | 1.97x |
| `cdr_serialize_to_buffer_message` | 222.5 | 123.8 | 1.80x |
| `cdr_serialize_to_buffer_point` | 173.6 | 97.0 | 1.79x |
| `cdr_roundtrip_point` | 350.8 | 203.8 | 1.72x |

### Allocation counts (Rust global allocator, per iteration)

| Path | Before | After |
|---|---:|---:|
| `to_native_value` / strings4 | 4 | 0 |
| `write_to_native` / strings4 | 6 | 2 |
| `write_to_native` / nested | 6 | 2 |
| `clone_out` / strings4 | 4 | 4 |
| `serialize` / strings4 | 14 | 3 |
| `serialize` / bytes1k | 6 | 3 |
| `serialize` / nested | 21 | 3 |
| `deserialize` / strings4 | 13 | 6 |
| `deserialize` / bytes1k | 6 | 3 |
| `deserialize` / nested | 21 | 7 |

CycloneDDS's own allocations (`dds_string_dup`, `DdsSequence`, via
`ddsrt_malloc`) go through C `malloc` and are not counted here; the timing gate
covers them.

### LTO and codegen-units: measured, not adopted

`lto = "thin"` with `codegen-units = 1` cost +7% on a cold
`cargo build --release -p cyclonedds` (8.54 s -> 9.14 s) and gave 2-7% on the
benches with tight confidence intervals, with one 5% regression
(`cdr_serialize_message`, 109.5 ns -> 115.4 ns). The workspace keeps the default
profile.

### Bench defects found while measuring

- `config_comparison` panicked: it created two topics with the same name and
  different QoS, which DDS rejects with `DDS_RETCODE_INCONSISTENT_POLICY`. Fixed
  by giving each QoS variant its own topic name.
- `throughput` measures a timeout, not throughput: each iteration writes 1000
  messages without draining the reader and then waits in a loop with a 30 s
  timeout (`benches/throughput.rs:61`). Three iterations take exactly 90 s. It is
  excluded from the CI workflow for that reason.

### Regression gate

- `cyclonedds-test-suite/tests/alloc_budget.rs` asserts exact per-iteration
  allocation budgets for the conversion paths. Allocation counts do not depend
  on hardware or load, which makes this the most stable gate.
- `.github/workflows/perf.yml` runs `bench-gate`: it measures base and head on
  the same runner (`cdr` + `conversions`) and compares them with
  `scripts/ci/check-bench-regression.sh`, comparing criterion's median estimate
  (the mean is the fallback). A versioned absolute baseline is
  deliberately not used: GitHub runners change hardware, so an absolute
  comparison would measure the machine rather than the code. Network benches run
  weekly and are informational only. Base and head are measured back to back, so
  a change in runner load between the two phases shifts every head benchmark the
  same way; the job therefore measures the head twice and compares the lower of
  the two estimates.

### `conversions` bench

Deterministic, network-free bench of the Rust <-> native conversion paths,
added as part of the regression gate:

| Benchmark | Mean (ns) |
|---|---:|
| `conversions/strings4/to_native_value` | 76.8 |
| `conversions/strings4/write_to_native` | 91.2 |
| `conversions/strings4/clone_out` | 73.5 |
| `conversions/bytes1k/to_native_value` | 28.2 |
| `conversions/bytes1k/write_to_native` | 37.0 |
| `conversions/bytes1k/clone_out` | 21.0 |
| `conversions/nested/to_native_value` | 87.0 |
| `conversions/nested/write_to_native` | 104.6 |
| `conversions/nested/clone_out` | 92.7 |

Two runs of identical code differ by up to 20% on the fastest benchmark
(`conversions/bytes1k/to_native_value`: 28.2 ns vs 23.6 ns), which is why the
gate requires both a relative worsening above the tolerance and an absolute
worsening above 5 ns. Without the floor the gate would fail on noise.
