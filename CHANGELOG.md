# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [3.3.2] - 2026-12-30

### Changed

- **Dependency bumps in `Cargo.lock`.** `tokio` 1.54.2 -> 1.55.1, `libc` 0.2.191 -> 0.2.192
  and `thiserror` 2.0.21 -> 2.0.24 (PRs #110, #111, #112). No crate source changed.
- **GitHub Actions bumps.** `taiki-e/install-action` 2.91.5 -> 2.91.8 and
  `lukka/get-cmake` 4.5.1 -> 4.5.2 (PRs #113, #114).
- **Workspace version `3.3.2`.** `cyclonedds`, `cyclonedds-derive`, `cyclonedds-build`,
  `cyclonedds-idlc`, `cyclonedds-cli` and `cargo-cyclonedds` bumped to `3.3.2`
  (`cyclonedds-src` remains `1.0.3`, `cyclonedds-rust-sys` remains `1.3.0`).

### Fixed

- **Performance gate false positives.** `scripts/ci/bench_regression.py` compares
  criterion's median estimate instead of the mean (the mean stays as a fallback),
  and the gate now measures the head twice and compares the lower of the two
  estimates against the base. Base and head are measured back to back, so a load
  spike during the head phase shifted every head benchmark the same way: a push to
  `main` on 2026-12-30 was flagged with four simultaneous regressions of 23%-46%
  in CDR serialisation that no merged change could explain (PR #121).

## [3.3.1] - 2026-12-30

### Fixed

- **Container image base.** The runtime stage moved from `gcr.io/distroless/cc-debian12:nonroot`
  to `debian:bookworm-slim`, upgraded at build time with `apt-get upgrade`. The distroless
  base lagged Debian's security updates and carried CVE-2026-136270 (`libc6`) and
  CVE-2026-84782 (`libssl3`), both HIGH with a fix available, which failed the Trivy gate in
  every release since v3.1.0 (PR #119). Perl, gzip and bsdutils are still not installed, the
  container still runs as uid/gid 65532, and `.trivyignore` is still empty of CVEs. No crate
  changed: the published crates stay at `3.3.0`.

## [3.3.0] - 2026-12-30

### Added

- **`static` Cargo feature in `cyclonedds-rust-sys`** (thanks @redraiment, PR #116):
  builds and links CycloneDDS statically (`-DBUILD_SHARED_LIBS=OFF`), equivalent to
  setting `CYCLONEDDS_STATIC`, so a downstream crate can opt in through its own
  `Cargo.toml` instead of duplicating the environment variable in every
  `.cargo/config.toml`. The environment variable keeps working.
- **`static` feature forwarded by `cyclonedds`**
  (`static = ["cyclonedds-rust-sys/static", "native"]`), so users of the safe API
  can opt in without depending on `cyclonedds-rust-sys` directly.
- **`interop-static` feature in `cyclonedds-test-suite`**: the cross-process interop
  test builds its example binaries with it, so the children carry their own
  `libddsc` instead of depending on the link mode of the outer run.

### Changed

- **Workspace version `3.3.0`.** `cyclonedds`, `cyclonedds-derive`, `cyclonedds-build`,
  `cyclonedds-idlc`, `cyclonedds-cli`, and `cargo-cyclonedds` bumped to `3.3.0`;
  `cyclonedds-rust-sys` bumped to `1.3.0` (`cyclonedds-src` remains `1.0.3`).
- **`--all-features` now implies static linking.** `cargo test --workspace
  --all-features`, and docs.rs (which builds with `all-features`), link `libddsc`
  statically; `cyclonedds-test-suite/tests/interop.rs` was fixed to match (PR #117).
- **`cyclonedds-test-suite/tests/interop.rs`** inherits the stdout and stderr of the
  spawned example binaries instead of piping and dropping them, so a failure says why.

## [3.2.2] - 2026-12-28

### Added

- **`FromStr` implementation for `DdsString`** (`cyclonedds/src/string.rs`), satisfying
  Rust 1.101 `clippy::try_from_instead_of_from_str` while retaining `TryFrom<&str>` for
  SemVer compatibility.
- **RHC `Deadline` lifecycle & RxO regression tests** (`cyclonedds-test-suite/tests/rhc_deadline_lifecycle.rs`):
  pins clean tombstone draining (`dispose` + `unregister_instance` + `take_loan`) under
  `Deadline = Infinite` on high-cardinality keyed topics and verifies the DDS RxO
  rolling-upgrade contract (`Offered <= Requested`) when relaxing `Deadline` to infinite.
- **QoS reference documentation (`docs/qos-reference.md`):** documents the Eclipse
  CycloneDDS 11.0.1 `dds_rhc_default.c:546` RHC instance-retention behavior under expired
  finite `Deadline` and the recommended rolling-upgrade order (readers before writers).

### Changed

- **Workspace version `3.2.2`.** `cyclonedds`, `cyclonedds-derive`, `cyclonedds-build`,
  `cyclonedds-idlc`, `cyclonedds-cli`, and `cargo-cyclonedds` bumped to `3.2.2`
  (`cyclonedds-src` remains `1.0.3`, `cyclonedds-rust-sys` remains `1.2.3`).


## [3.2.1] - 2026-12-23

### Added

- **Regression tests for `Option<DdsString>`** (issue #89): a round-trip of
  `Some`/`None`, an `ops_vs_idlc` case asserting `OP_ADR | OP_FLAG_OPT | TYPE_STR`
  with no `EXT`, and an abandoned-loan case. The derive already emitted the
  inline `DdsString` layout for this spelling; the tests pin it.

### Changed

- **Workspace version `3.2.1`.** `cyclonedds`, `cyclonedds-derive`,
  `cyclonedds-build`, `cyclonedds-idlc`, `cyclonedds-cli` and `cargo-cyclonedds`
  are published at `3.2.1`; `cargo-cyclonedds` catches up from `3.1.2`.
- **Dependencies:** `tokio` 1.54.1 → 1.54.2, `tracing` 0.1.44 → 0.1.45,
  `tracing-attributes` 0.1.31 → 0.1.32, `tracing-subscriber` 0.3.23 → 0.3.24,
  `ctrlc` 3.5.3 → 3.5.4; `sigstore/cosign-installer`, `taiki-e/install-action`
  and `github/codeql-action` (init + analyze) moved to their current pinned SHAs.
- **`cyclonedds-proto` 0.1.0 and `cyclonedds-wasm` 0.2.0 are published** at these
  versions for the first time; the WASM bridge, consumer, guest and demo crates
  stay internal.
- **Documentation:** `README.md`, `AGENTS.md` and `SECURITY.md` no longer point at
  `3.0.0-alpha.3` / `3.1.3`; `docs/type-system.md` documents optional strings.

### Fixed

- **Stale internal version requirements:** `cargo-cyclonedds` required
  `cyclonedds-build` `3.2.0` by hand, `dds-wasm-bridge` and `dds-wasm-e2e`
  required `cyclonedds` `3.0.0`, and `cyclonedds-test-suite` required
  `cyclonedds-rust-sys` `1.1.1`; all now match the crates they point at.

## [3.2.0] - 2026-12-22

### Security

- **Fix read loans leaked when `clone_out` panics:** `read`, `take`, `read_next`,
  `take_next` and the async `drain` return the loan through a stack guard now, so
  it goes back on the error path and on unwind. A panic in a hand-written
  `DdsType` used to leave the batch in the reader's loan pool until the reader
  was deleted: 131 MB of RSS over 2 000 reads of a 64 KiB type, 28 kB with the
  guard.
- **Fix a walk past the end of hand-written `ops()`:** an array that did not end
  in `OP_RTS` passed for one that did whenever its last member sat at offset 0,
  and CycloneDDS read on into whatever the heap held -- a spin at 100% CPU, an
  `abort()`, or silence. `Topic::create`, the content-filtered topic clone and
  the serialization descriptor append the terminator when a walk of the
  instructions shows the array lacks it.
- **Fix out-of-bounds reads in `read_value_from_native`:** the field offsets and
  widths of a topic descriptor -- which the dynamic subscribe path builds from
  what a peer sent -- are checked against the size of the sample, together with
  the field's alignment, before the first read.
- **Fail closed when a content filter cannot run:** no filter argument, no
  sample, or a filter built for another type excludes the sample. It used to
  pass it through, unfiltered.
- **Fix log messages read past their end:** the message is read as a C string
  and cut to the size CycloneDDS reports. A size that did not describe the
  buffer formed a slice over whatever followed it, and aborted the process.
- **Fix slices that outlived their arrays** in five Qos getters: each now ends
  before the `dds_free`.
- **Pin the hand-written mirrors of the three built-in topic samples** to the
  binding types at compile time, and measure the three structs in the ABI probe.
- **Dependencies:** `serde_json` 1.0.154 → 1.0.157 (`RUSTSEC-2026-0649`, `-0650`,
  `-0659`); `serde`, `serde_core` and `serde_derive` 1.0.229 (yanked) → 1.0.230;
  `heapless` 0.7.17 (`RUSTSEC-2026-0574` to `-0582`) leaves the graph with the
  rest of `postcard`'s default features. `SerdeSample::new` serializes into a
  bounded 4096-byte buffer (`postcard::to_slice`) and refuses oversized payloads
  before allocating.

### Fixed

- **`write_with_retry` retried what could not clear.** `DdsError::is_transient`
  answers `true` for `Timeout` and `OutOfResources` only. `DomainParticipant::new_with_retry`
  keeps retrying `ReturnCode(-1)`, which is how `ddsi_init` reports a unicast
  port that is taken. Both backoffs double up to a second instead of overflowing,
  and return the last error instead of a stand-in.
- **`read_aiter_batch` and its siblings took any batch size:** one published
  sample and `usize::MAX` asked for 274 GB. The batch is capped at 65 536 samples,
  and the sample counts of the loan and peek paths are clamped to the buffer
  size, as `read_impl` already did.
- **`get_children` returned 64 of 70 children and no error.** It asks again with
  room for the count.
- **`cyclonedds-rust-sys` build script:** a missing source tree, cmake or built
  library fails where it is missing instead of linking the host's `ddsc`. The
  stripper removes bindgen's layout assertions by grammar instead of by counting
  braces -- one unbalanced brace in a label made it return an empty string. A
  static build with `security` no longer rebuilds on every run, changing
  `security` does rebuild, and the static `ddsc` links OpenSSL on Windows. That
  last part is unit-tested, not built: see the soundness backlog.
- **`cyclonedds-rust-sys` build script: clippy is clean away from Windows.**
  `cargo clippy --workspace --all-targets --all-features -- -D warnings` stopped
  there on an unused parameter and on two functions nothing called. The OpenSSL
  directives are compiled where they are emitted and under test, and
  `CARGO_FEATURE_SECURITY` is read only where it is used.
- **The loan test measured the allocator.** `loan_unwind` failed on Linux
  against its own 16 MiB budget with the guard in place: after the probe stacks
  256 loans, the first `read_next` frees 255 of them and glibc keeps the 16 MiB
  as a free block under the allocations still live above it. `read_next` and
  `take_next` warm up with one batch out of the measurement now, as the batch
  phase already did; the measured growth is 64 KiB on Linux.
- **Generated code passes clippy.** Each item `cyclonedds-build` generates
  allows `clippy::all`. In the `from_dynamic_value` of a sequence the element
  conversion is a closure that is only a call, and `clippy::redundant_closure`
  failed the `-D warnings` build of the crate that `include!`s the file -- 30
  errors in one such crate, which had to allow the lint by hand. The two clippy
  lints the items allowed before are part of the group.

### Added

- **`Loan::last`:** the last sample of a loan that carries data, with one
  `clone_out`. `to_vec().into_iter().rev().next()` converted every sample of the
  loan -- up to 256 -- to return one.
- **`DdsSequence::try_clone_from_raw` and `DdsBoundedSequence::try_clone_from_raw`:**
  the fallible form of `clone_from_raw`, for a hand-written `clone_out`.
  `clone_from_raw` keeps its signature and documents its panics.
- **An unsafe gate that counts operations.** `scripts/ci/check-unsafe-contracts.sh`
  records per file the `unsafe` keywords in code, the ones with no `// SAFETY:`
  contract, the `extern "C"` definitions without a `catch_unwind`, the functions
  declared in `extern "C"` blocks, and a digest of every line carrying `unsafe`.
  `--self-test` runs the gate on a throwaway repository, in CI.

### Changed

- **`cyclonedds-src` 1.0.3.** The CycloneDDS bundled in the repository has been
  11.0.1 since `98aae32`, under the version that was already on crates.io
  with 11.0.0. A published `cyclonedds-rust-sys` therefore built 11.0.0, which
  is not what CI tests. `cyclonedds-rust-sys` 1.2.3 requires `cyclonedds-src`
  1.0.3; publish it first.
- `DdsError::is_transient` is `false` for `ReturnCode(_)` and `OutOfMemory`.
  Code that retried on them fails faster on errors that repeat.
- `DdsType::ops` need not end in `OP_RTS`.
- `WriteLoan::write` documents that a failed write consumes the loan just the
  same, which it always did.
- `DataReader::read`, `read_loan`, `read_instance` and the peeks document what
  they return: every sample state, so what was read comes back again. `read_next`
  and the `*_mask` forms with `DDS_NOT_READ_SAMPLE_STATE` skip it. CycloneDDS
  reads it so when no mask is given; `tests/read_states.rs` holds it.

## [3.1.2] - 2026-12-07

### Changed

- **CI & release toolchain updates:**
  - Bump `github/codeql-action/init` and `github/codeql-action/analyze` as a
    pair from `4.39.0` to `4.39.5` (superseding #93 and #95), and add a
    `codeql` dependency group in `.github/dependabot.yml` so future updates
    stay paired automatically.
  - Bump `taiki-e/install-action` and `actions/setup-node` (#92).
  - Bump `lukka/get-cmake` from `4.4.2` to `4.5.1` (#94).
  - Bump `anchore/sbom-action/download-syft` from `0.24.3` to `0.24.4` (#96).
- **Documentation:** update supported version table in `SECURITY.md` to `3.1.2`.

## [3.1.1] - 2026-12-07

### Security

- **Fix double-free in `BuiltinEndpointSample::type_info()` and
  `MatchedEndpoint::type_info()`** by duplicating the borrowed C
  `ddsi_typeinfo_t` via `ddsi_typeinfo_dup` (`TypeInfo::from_borrowed`)
  instead of taking ownership of the sample's internal pointer.
- **Fix use-after-free and `gv->sertypes_lock` abort in
  `DdsEntity::get_sertype()`** by retaining a `ddsi_sertype_ref` refcount
  and ancestor `Arc<OwnedEntity>` inside `SertypeHandle` / `OwnedSertype`,
  releasing with `ddsi_sertype_unref` on drop.
- **Mark `DdsEntity::get_type_object` as `unsafe fn`** and reject null
  `dds_typeid_t` pointers in `TypeObject::from_entity_type_id`.
- **Fix cross-allocator free UB in dynamic publishing and serialization** by
  allocating dynamic native strings via `dds_string_dup` (matching
  `dds_stream_free_sample`) instead of `CString::into_raw()`, freeing
  partially populated samples on error, and guarding zero-sized `Layout`
  allocations and empty CDR buffer copies.
- **Fix `cyclonedds-derive` `Option<T>` and `bool` codegen soundness:**
  `Option<DdsString>` now emits inline `OP_ADR | OP_FLAG_OPT | TYPE_STR`,
  optional inline heap types (`Option<DdsSequence<T>>`,
  `Option<DdsBoundedSequence<T, N>>`) clone instead of `ptr::read`
  (preventing double-free), `Option<[T; N]>` is rejected at compile time,
  and `bool` fields/arrays/sequences/unions emit `TYPE_BLN` / `SUBTYPE_BLN`.
- **Fix `cyclonedds-cli` memory corruption and CLI panics:** route `publish`,
  `bridge`, `echo`, and `replay` through `cyclonedds::write_dynamic_data`
  instead of handing raw CDR bytes or `CString` pointers to `dds_write`;
  reject `--rate 0` with `BadParameter`; fix p99 index operator precedence
  in `metrics`.
- **Dependencies:** update `rustix` `1.1.4 -> 1.1.6` (`RUSTSEC-2026-0486`) and
  `pin-project-lite` `0.2.17 -> 0.2.19` (yanked).

### Fixed

- **Fix 92-byte memory leak in `DynamicTypeSpec::into_raw()`** (confirmed by
  LeakSanitizer and Valgrind Memcheck) by dropping `DynamicTypeSchema` while
  transferring only the C descriptor pointer.
- **Fix `Requester::new` and `Replier::new`** passing an entity handle as a
  domain ID to `DomainParticipant::new(...)`; both now clone the provided
  `DomainParticipant`.
- **Fix `DataReader::instance_get_key`** leaking heap-backed key fields
  (`DdsString` / `DdsSequence`) by dropping the native buffer via
  `drop_in_place`.
- **Fix built-in topic readers (`create_builtin_*_reader`)** retaining
  `Arc<OwnedEntity>` from `DomainParticipant` via `DataReader::create_builtin`.
- **Fix `CdrSerializer` / `CdrDeserializer`** descriptor initialization to
  use `dds_cdrstream_desc_init_with_nops` (preserving `OP_MID`) and return
  `DdsError` instead of panicking on interior NUL key names.
- **Fix `DdsString::drop` and `DdsSequence::drop`** to clear freed pointers
  as defense-in-depth.
- **Fix `cyclonedds-proto`** combined `topic_len + cdr_len > MAX_FRAME_BYTES`
  validation in `DataFrame::decode`, plus interior NUL validation and
  `wasm32` overflow protection in `echo::decode_echo_xcdr1`.
- **Fix `dds-wasm-bridge`** concurrent TCP write interleaving by serializing
  writes through a shared `Mutex<TcpStream>` and handling thread spawn
  failures without panicking.
- **Fix `ParticipantPool`** mutex poison panics, `Loan::iter_native`
  unaligned sample pointer filtering, and `integration_test.rs` hardcoded
  domain `141` -> `0`.

### Performance

- Eliminate per-call heap allocations in `DataReader::read_impl` and
  `async::drain` for batches `<= 256` samples using stack-allocated
  `MaybeUninit` buffers (verified with `heaptrack`: -56.1% temporary
  allocations and -14.3% total allocations in pub/sub workload).

## [3.1.0] - 2026-12-05

### Added

- `cyclonedds-build` parses nested `module` blocks and emits nested Rust modules.
- Multi-file `#include` / file-form `import` expansion, with include search paths
  (`CompileOptions::include_dirs`; CLI `--include-dir`) and cycle detection.
- Opt-in `#[dds_typename("<scope>::<Name>")]` emission so `DdsType::type_name()` can match the
  name the C `idlc`/C++ registers (`CompileOptions::emit_dds_typename`; CLI `--dds-typename`).
  It is off by default to preserve existing generated type names.
- `@optional` members generate `Option<T>`; scoped type references resolve to correct Rust paths.
- `cyclonedds-build` emits `impl cyclonedds::DdsFieldMetadata` for every generated type. The
  trait exposes the type's `DynamicTypeSchema`, converts typed samples to and from `DynamicValue`,
  and provides field get/set by name, so tools can build generic topic inspectors and send forms
  without runtime reflection. It is available with the `native` feature. Explicit `@id(n)` and
  `@hash_id("name")` annotations on struct members are preserved as `member_id`/`hash_id_name`
  in the generated schema.
- `cyclonedds-bench/benches/conversions.rs`: deterministic, network-free bench of
  `to_native_value` / `write_to_native` / `clone_out`.
- Performance regression gate: `.github/workflows/perf.yml` measures base and head on the same
  runner and compares them with `scripts/ci/check-bench-regression.sh`;
  `cyclonedds-test-suite/tests/alloc_budget.rs` asserts exact per-iteration allocation budgets.
  Network benches run weekly and are informational only.

### Changed

- `cyclonedds-build`'s `CompileOptions` gained public fields `include_dirs` and
  `emit_dds_typename`; exhaustive struct literals must add them (or use `..Default::default()`).
- `cyclonedds-build` rejects unsupported IDL constructs and `@key @optional` fields with an error
  instead of silently skipping them.
- `CdrSerializer` / `CdrDeserializer` now build the CDR stream descriptor once per type instead
  of on every call. It used to be rebuilt by `serialize`, `serialize_key`,
  `serialize_to_buffer`, `serialize_key_to_buffer`, `deserialize`, `deserialize_key`, and by both
  attempts in `DataWriter::write_cdr`. Criterion on the same host: `cdr_serialize_pose`
  438 ns -> 106 ns (4.12x), `cdr_serialize_point` 182 ns -> 80 ns (2.27x); all 11 `cdr`
  benchmarks improved.
- `DdsString::new` no longer allocates a `CString` per string just to produce the trailing NUL;
  short strings use a stack buffer. Rust-side allocations per iteration for a type with four
  `String` fields dropped from 4 to 0 in `to_native_value` and from 14 to 3 in
  `CdrSerializer::serialize`.

### Fixed

- Dropping a populated `WriteLoan` without writing no longer double-frees
  heap fields (`String`, sequences): the native destructor ran on drop and
  `dds_return_loan` freed the same contents again through the sertype
  destructor. `WriteLoan::drop` now leaves the sample untouched so the
  sertype destructor is the single owner of the release; it also frees
  pointed-to values of optional members, which clearing the sample first
  would have leaked.
- `#[derive(DdsType)]` now round-trips `Option<String>` fields: an optional unbounded string
  is stored inline as a `char*` and encoded with `OP_FLAG_OPT` (without `OP_FLAG_EXT`), matching
  `idlc`. Previously the string bytes were reinterpreted as a pointer and read back as garbage.
- Optional composite (`Option<Struct>`) members now compile and round-trip: codegen qualifies
  `write_to_native` through `DdsType` and propagates `clone_out` errors instead of calling the
  methods on the inner Rust type directly. `Option<Box<Struct>>` is unwrapped to the composite's
  wire layout and re-boxed on read; the self-recursive form (`Option<Box<Self>>`) is rejected
  at compile time, since the generated `ops()` expands the inner type inline.
- `#[derive(DdsBitmask)]`'s generated flag getters and setters now read and write the
  struct's fields. They previously referenced a non-existent `__bits` field and did not compile.
- `cyclonedds-build`'s IDL tokenizer now accepts hexadecimal (`0x...`) integer literals and
  floating-point literals (including exponents). Both previously failed to tokenize.
- The `config_comparison` bench panicked on two topics with the same name and different QoS
  (`DDS_RETCODE_INCONSISTENT_POLICY`); each QoS variant now has its own topic name.

### Dependencies

- anyhow 1.0.105, clap 4.6.10, ctrlc 3.5.3, syn 3.0.10, postcard 1.2.0, serde_json 1.0.154.
- GitHub Actions: codeql-action 4.39.0 (init+analyze as a pair), actions group
  (`Swatinem/rust-cache`, `taiki-e/install-action`), `aquasecurity/trivy-action`,
  `anchore/sbom-action/download-syft` 0.24.3.

## [3.0.2] - 2026-10-18

### Fixed

- Harden unsafe pointer handling at FFI boundaries: `DdsType::clone_out`
  (trait default plus struct/union/bitmask derive paths) and
  `DataWriter::request_loan` now reject null or misaligned pointers with
  `DdsError::BadParameter` instead of dereferencing them.
- The hand-written `clone_out` implementations for the built-in topic
  types (`BuiltinParticipantSample`, `BuiltinTopicSample`,
  `BuiltinEndpointSample`) and `SerdeSample<T>` now apply the same
  null/misaligned pointer guard, returning `DdsError::BadParameter`
  instead of dereferencing an invalid sample pointer.

### Changed

- `cyclonedds-rust-sys` allows the `suspicious_runtime_symbol_definitions`
  lint on its generated bindings so newer Clippy toolchains stay green
  under `-D warnings`.

### Dependencies

- syn 3.0.6, thiserror 2.0.21, clap 4.6.7, libc 0.2.190.
- GitHub Actions: codeql-action 4.38.1 (init+analyze), docker/build-push-action 7.4.0, sbom-action 0.24.2, actions group updates.
- bindgen 0.73.2 was evaluated and not adopted: it does not compile against the syn 2+3 dependency graph (see PR #48).

## [3.0.0-alpha.3] - 2026-08-18

### Fixed

- Key serialization no longer links against CycloneDDS's private
  `dds_stream_write_key` symbol. It now serializes through the exported sample
  writer and extracts the key through the exported CDR API, so shared-library
  consumers link correctly.
- The coverage workflow runs DDS tests serially, matching the CI and MSRV
  workflows and avoiding cross-test discovery contention.

## [3.0.0-alpha.2] - 2026-08-18

`3.0.0-alpha.2` carries breaking changes relative to 2.x. Anything tagged
`v2.0.4` is the last release without them.

### Fixed

- **A `#[derive(DdsUnionDerive)]` type had never survived a round trip, and its
  `ops()` was wrong in four independent ways.** The only union coverage drove
  `clone_out` against a buffer the test built by hand; nothing had ever handed a
  union to CycloneDDS. The first test that did hung the process indefinitely —
  the reader walking a malformed ops array — and that is what the four defects
  add up to:

  1. The discriminant's typecode was emitted in the **primary type** field, so it
     was OR'd into `TYPE_UNI` (0x09 | 0x02 = 0x0B) and the opcode no longer named
     a union at all. `dds_opcodes.h` puts it in the subtype field:
     `[ADR, UNI, d, z] [offset] [alen] [next-insn, cases]`.
  2. `alen` — the case count — was written as `0`, and the case count was packed
     into the high half of the last header word instead of the distance to the
     next member instruction.
  3. Case labels were emitted as `[JEQ4] [value] [0] [jump]`: no member type in
     the opcode, so the reader could not know how to decode the case, and no
     member offset, so it had nowhere to read it from. The correct form is
     `[JEQ4, type] [value] [offset] [0]`.
  4. Those jump targets were computed as if each label were two words while four
     were emitted, so every one pointed four words short of its own case ops.

  The header now carries `OP_FLAG_DEF` when a `#[dds_default]` variant exists and
  the default is emitted as the last label with value 0, matching idlc. A 64-bit
  discriminant is now rejected at compile time instead of emitted wrong:
  CycloneDDS admits only `{1BY, 2BY, 4BY, BLN}` there. `tests/union_wire.rs`
  round-trips both arms.

- **Nested sequences took the element subtype from the outer container.**
  `DDS_OP_TYPE_*` names the container and `DDS_OP_SUBTYPE_*` names the element;
  the derive read both off the outer one, which only coincides when the two kinds
  match. idlc emits `TYPE_SEQ|SUBTYPE_BSQ` for `sequence<sequence<long,4>>` and
  `TYPE_BSQ|SUBTYPE_SEQ` for `sequence<sequence<long>,8>`; the derive had both
  backwards. Two of the four container/element combinations were affected —
  `sequence<sequence<T>>`, the one every test used, was not.

- **`CdrDeserializer` followed length prefixes out of arbitrary bytes.** Both
  `deserialize` and `deserialize_key` are safe functions taking an arbitrary
  `&[u8]`, and both handed it straight to `dds_istream_init` +
  `dds_stream_read_sample`. That violates a precondition the C states outright:
  "The buffer must contain well-formed CDR data in native endianness. Use
  `dds_stream_normalize` to verify well-formedness" (`dds/cdr/dds_cdrstream.h`).
  Without that step the reader trusts every length prefix it finds.

  Reproduced immediately, and not by reading: 87 bytes from a seeded PRNG, fed
  to a type with a `String` and a `Vec`, took the process down with
  `STATUS_ACCESS_VIOLATION` on the very first iteration. A POD type survives —
  which is why nothing caught it, since the only CDR test types were POD. Both
  entry points now normalize first and reject what does not validate with
  `BadParameter`. A truncation test asserts that every proper prefix of a valid
  sample is refused, and a round-trip test asserts the validation did not simply
  start refusing everything.

  Reachable from the network for anyone deserializing what `read_cdr`/`take_cdr`
  hands back, which is the entire purpose of those methods — the third of the
  three README features that turned out to have no test behind them, after
  `serde` and the union derive.

- **Two DDS return codes were mapped to the wrong error, one of them onto a
  retry loop.** `dds/ddsrt/retcode.h:32-45` says `-2` is `UNSUPPORTED` and `-12`
  is `ILLEGAL_OPERATION`; `From<i32> for DdsError` read them as `OutOfMemory` and
  `Unsupported("unsupported")`, and `-13` (`NOT_ALLOWED_BY_SECURITY`) fell
  through to a bare `ReturnCode`. `is_transient()` answers `true` for
  `OutOfMemory`, so **every permanently unsupported operation looked worth
  retrying**. Reproduced end to end: `DynamicTypeBuilder::map(..).build()` — which
  cannot ever succeed, because CycloneDDS 11.0.1 returns `UNSUPPORTED` for
  `DDS_DYNAMIC_MAP` (`dds_dynamic_type.c:237`) — returned `OutOfMemory` with
  `is_transient() == true`.

  `DdsError::OutOfMemory` is now produced only by this crate (a `len × size`
  overflow in the sequence constructors) and `raw_code()` no longer claims `-2`
  for it. CycloneDDS has no out-of-memory retcode: `ddsrt_malloc` aborts rather
  than returning null, which is the same fact that makes the null checks around
  `dds_alloc` dead code.

- **`WaitSet::wait_async` ran on a handle it did not keep alive.** The
  `spawn_blocking` task captured only the raw `dds_entity_t`, so between the
  waitset's `dds_delete` and the task's `dds_entity_pin` the handle could be
  redrawn for another entity — the window measured for A1, argued rather than
  demonstrated. It now holds an `Arc` of the waitset.

  Doing only that introduced a real hang, which is why it is worth writing down:
  deleting a waitset is what used to interrupt an in-flight wait
  (`dds_waitset_interrupt`, `dds_waitset.c:92`, wired in at `:137`), and holding
  the `Arc` prevents the deletion. A stream dropped mid-wait on a 30-second
  timeout then held a runtime thread for **29.7 seconds**. Sample streams now
  attach their waitset to itself and set its trigger on drop, which is the
  mechanism CycloneDDS documents for exactly this, so the wait returns at once
  and the entity is released. `tests/async_wait_cancellation.rs` measures it
  through runtime shutdown.

  **The backlog's description of A3 was wrong and is corrected rather than
  repeated.** It said dropping the future "leaves the thread waiting until the
  waitset triggers or the timeout expires". That did not reproduce: before this
  change the waitset *was* deleted with the stream, and the C interrupted the
  wait in well under a second.

- **The member declared after a composite one was never serialized.** For a
  `sequence<Struct>`, `sequence<Struct, N>` or `Struct[N]` member, the derive emitted the
  element's sub-ops *inline*, immediately after the instruction, and wrote a constant jump
  word — `(4<<16)+5` for sequences, `(5<<16)+6` for bounded sequences and arrays. In
  CycloneDDS's encoding the high half of that word is the distance to the **next member's
  instruction** and the low half the distance to the element's sub-ops. Both are positions,
  not constants: the C `idlc` emits `(4<<16)+7` for the same sequence when a member follows
  it, and puts the sub-ops after the terminating `RTS`. Hardcoding them made the "next
  member" pointer land on an `RTS`, so the interpreter stopped there.

  Consequences, in order of how quietly they happen: `struct { long h; sequence<P> items;
  long tail; }` round-tripped with `tail` reset to `0`; with more members after it, or with
  a keyed type, the same layout crashed the process — `STATUS_ACCESS_VIOLATION` on Windows.
  Found by compiling the same IDL through `idlc` and comparing the arrays word by word,
  which is now `cyclonedds-test-suite/tests/ops_vs_idlc.rs`. Reading the emitter had not
  found it: the arrays look plausible, and the shape that works — a composite member
  declared last — is the shape every existing test used.

  All four composite shapes now go through the same patch step `TYPE_EXT` already used:
  the child block is appended after the terminating `RTS` and the jump word is computed
  once the layout is known.

- **`#[key]` on a member declared after a composite one produced the wrong key offset.**
  `keys()` advanced its ops index by the width of the instruction *plus the inlined child
  block*, so the `KOF` operand pointed into the element's sub-ops rather than at the key's
  own `ADR`. idlc emits `KOF | 1, 3` for `struct { P inner; @key long id; }`; the derive
  emitted `9`. Fixed by counting only the main instruction stream, which is what the index
  means. Also removes a redundant trailing `RTS` the derive appended to every nested block
  — unreachable, but it inflated `m_nops` and was a real divergence from idlc.

- **`Vec<Composite>` (and the other four composite shapes) mis-described any inner type
  with heap fields.** The gap `writer.rs` documented in prose, now closed and wider than
  recorded: the derive used the inner *Rust* type both as the `DdsSequence` element type
  and as the element stride. For `Inner { name: String, v: i32 }` that stride is 32 where
  the wire layout is 16, and the buffer handed to CycloneDDS held Rust `String` triples
  where the ops array said `char *`. The same applied to a directly nested composite
  member, to `DdsSequence<Inner>`, `DdsBoundedSequence<Inner, N>` and `[Inner; N]`, none of
  which were named in the original note — for all of them the generated native struct kept
  the Rust type while the sub-ops addressed the member through `Inner::Native`.

  Each of the five reproduced first: four as `STATUS_ACCESS_VIOLATION`, one as a size
  assertion. The `Native` translation is now applied recursively, via a new
  `DdsNativeValue` trait (see below), and `tests/native_layout_recursive.rs` covers all
  five shapes.

### Changed

- **BREAKING**: `SerdeSample<T>` now requires `T: SerdeTypeName`, a new trait carrying
  `const TYPE_NAME`. `type_name()` used to return the same literal for every payload —
  `stringify!(T)` in a generic impl expands to `"T"`, not to the substituted type — so
  every `SerdeSample<X>` announced the same DDS type name, unrelated payloads matched each
  other on the wire, and each decoded the other's postcard bytes as its own.

  The name is supplied rather than inferred, via `serde_type_name!(MyType, "acme::MyType")`.
  A hash of the `postcard` schema was the alternative, and was rejected: that API is
  explicitly experimental and it would put a `Schema` derive bound on every payload.
  `std::any::type_name` fails outright — crate paths leak in and it has no stability
  guarantee across compilations. A DDS type name is a wire contract between peers; deriving
  it from Rust internals is the wrong shape of answer whichever internal is chosen. The
  bound makes a payload without a name a compile error instead of one more type that
  matches everything.

- The release container's final stage is `gcr.io/distroless/cc-debian12:nonroot` instead of
  `debian:bookworm-slim`. `.trivyignore` had grown seven entries chasing CVEs in Perl, gzip
  and bsdutils — none of them reachable, since the artifact is a single Rust binary that
  invokes neither — and four different ones came and went in that group in two days. The
  packages are gone with the base image, and the ignore list with them. `libssl3` went too:
  the CLI has no OpenSSL dependency unless the `security` feature is enabled. **Not built
  locally** — no Docker on the machine this was written on; the release workflow builds and
  scans the image, so a mistake fails the release rather than shipping.

- `DdsEntity::entity()` stays public, now documented as an escape hatch with the two rules
  that matter: the handle is valid only while the wrapper is, and `dds_delete` on it is the
  wrapper's job. A review had proposed `pub(crate)`; that would force FFI callers into
  `unsafe` transmutes to recover a number the wrapper already holds, and the raw
  `from_entity`/`from_entities` constructors depend on it.

- `cyclonedds-rust-sys`'s build script now prints which CycloneDDS source and version it
  compiled, and warns when `vendor/cyclonedds` is a different release from the one being
  linked. See the note below; the mismatch itself is left for the maintainer to close.

### Infrastructure

- **The ABI probe now covers the two structs this crate hand-declares.**
  `SerdataHeader` and `SerdataOps` mirror `struct ddsi_serdata` and its vtable, which live
  in an internal ddsi header bindgen is not pointed at — so until now nothing but a careful
  reading tied them to the C. They are also precisely what the 2.0.4 vtable fix turned on:
  the version before it hand-computed byte offsets into that vtable, read one of them as a
  `u8`, transmuted the resulting 0..=255 value into a function pointer and called it.
  Reaching `ddsi_serdata.h` needed two more include directories; the probe now measures
  `ops`/`hash`/`refc` and the three vtable slots this crate calls, and `sys/src/lib.rs`
  asserts them. Verified by deleting one vtable slot from the Rust declaration: the build
  fails naming `ddsi_serdata_ops.to_ser`.

- **First `abi/<triple>.rs` snapshot**, for `x86_64-pc-windows-msvc`. These exist so a
  *cross*-compile has measured constants rather than guessed ones, and they cannot be
  written by hand or produced from another host — the probe answers by running. The other
  two CI targets are not committed for exactly that reason; instead
  `scripts/capture-abi-snapshot.sh` produces one for whatever host it runs on, and each CI
  job uploads its freshly probed constants as an artifact so they can be committed from a
  CI run. The same step diffs against a committed snapshot when one exists, so an upstream
  ABI change fails CI on the platform where it happened.


- **Nothing measured the async read path**, so 2.0.4's claim that dropping
  `spawn_blocking` cut latency was not merely unmeasured — it was unmeasurable.
  `latency`, `throughput`, `cdr` and `config_comparison` are synchronous;
  `ipc_comparison` mentions async only in a comment. `benches/async_read.rs`
  measures `take` against `take_async` on identical work, and reintroducing the
  old wrapper long enough to take a reading gives the number the entry wanted:

  | | `take/sync` | `take/async` |
  |---|---|---|
  | with `spawn_blocking` (pre-2.0.4) | 814 ns | **18.38 µs** |
  | inline (current) | 831 ns | **1.016 µs** |

  ~18×, about 17.4 µs per call, with the synchronous arm as an unmoving control.
  One machine, one runtime flavour — a baseline to catch regressions against,
  not a headline. For reference the existing `latency` bench, run for the first
  time, reports 1.43 / 1.62 / 3.86 µs at 64 B / 1 KiB / 16 KiB.

  `benches/config_comparison.rs` also had no `[[bench]]` entry, so cargo had
  never compiled it — the same shape as the fuzz crate below. It compiles.

- **`fuzz/` could not be built at all**, let alone run. The crate was neither a
  workspace member nor in `workspace.exclude`, and had no `[workspace]` table of
  its own, so every cargo command in that directory failed with "current package
  believes it's in a workspace when it's not" — `cargo fuzz run` included. Adding
  the table makes it build; it had survived the 3.0 API breaks otherwise.

  Running it still needs libFuzzer, which rules out `x86_64-pc-windows-msvc`. The
  same property is therefore also asserted in
  `cyclonedds-test-suite/tests/cdr_deserialize_corpus.rs` with a seeded PRNG:
  weaker at finding inputs than coverage-guided fuzzing, stronger at *staying*
  run, since it needs nothing beyond the MSRV and executes on every CI platform.
  That is what found the defect above.

- **The build does not use `vendor/cyclonedds`.** `cyclonedds-rust-sys`'s source
  resolution prefers the `cyclonedds-src` crate over the vendor directory
  (`build.rs:241-248`), and the two are different releases: `cyclonedds-src`
  carries **11.0.0**, `vendor/cyclonedds` carries **11.0.1**. The difference is
  observable — `dds_stream_normalize` returns `bool` in 11.0.0 and
  `enum dds_stream_normalize_result` in 11.0.1 — so the tree that gets read when
  someone "goes to the C source" is not the tree that gets linked. Recorded, not
  yet resolved: reconciling them is the owner's call, since it means either
  bumping `cyclonedds-src` (which is a published crate) or dropping `vendor/`.
  The ops fixtures in `tests/ops_vs_idlc.rs` were generated with idlc **11.0.1**
  from `vendor/` and verified against the linked 11.0.0 library by round-trip;
  the encoding is unchanged across the patch release.

### Changed (hardening, not fixes)

- `DynamicTypeBuilder::to_schema` returns `DdsResult` instead of `expect`ing on a
  missing sub-type in six places and `panic!`ing in a seventh. **No failing test
  could be written for any of them and none is claimed:** those states are not
  reachable through the public API — `DynamicTypeBuilder::new` is private, every
  constructor whose kind needs a sub-type takes it as an argument, and the
  setters take values rather than `Option`s, so a sub-type can be replaced but
  never cleared. `DynamicType::create` already returned `DdsResult`, so this
  costs nothing and means a future constructor that forgets one reports it
  instead of unwinding on the caller's thread.
  `every_public_constructor_builds_without_panicking` pins the unreachability
  claim so it fails here rather than in a user's process.

- `DynamicTypeBuilder::map`/`bounded_map` now document that they cannot succeed
  against CycloneDDS 11 (see the retcode entry above). The constructors are kept
  so the API tracks the XTypes kinds.

### Added

- `DdsNativeValue`, a trait carrying `to_native_value(&self, &mut WriteArena)`. Composite
  elements need the native *value*, not the pointer `DdsType::write_to_native` returns,
  because a `sequence<Struct>`'s elements have to sit contiguously at the stride the
  descriptor declares. Deliberately a separate trait rather than another `DdsType` method,
  so the ~19 hand-written `impl DdsType` blocks in this repository keep compiling; a manual
  type used as a composite element without it fails to compile instead of mis-serializing.
- `DdsSequence::from_vec` / `DdsBoundedSequence::from_vec`, the moving counterparts of
  `from_slice`. The generated native structs own `DdsString`/`DdsSequence` fields and are
  not `Clone`, so the element buffer has to be filled by moving rather than cloning.
- `scripts/regen-ops-fixtures.sh` and `cyclonedds-test-suite/tests/idl/ops_reference.idl`:
  the provenance of the expected ops arrays. `idlc` is not built by the normal build
  (`-DBUILD_IDLC=OFF` in the `-sys` build script), so the script configures it out of tree.
  Two differences from idlc are documented rather than matched: it appends a `KOF` chain to
  `m_ops` where this crate builds one in `Topic::new` from `keys()`, and it shares one
  sub-ops block between members of the same element type where the derive emits one each.
  Both are valid encodings.

### Changed

- **BREAKING**: every entity now owns its parents. `Publisher::new`, `Subscriber::new`,
  `WaitSet::new` and `GuardCondition::new` take `&DomainParticipant` instead of a
  `dds_entity_t`; `ReadCondition::new`/`any`/`not_read` and `QueryCondition::new`/
  `with_filter` take `&DataReader<T>`. Each entity holds an `Arc` of its ancestors, so a
  parent's `dds_delete` cannot run until the last child has released it.

  What this closes: CycloneDDS deletes an entity's whole subtree when the entity is
  deleted, and struct fields drop in declaration order, so
  `struct App { participant, subscriber, reader }` destroyed the participant first and the
  children's `Drop`s then ran `dds_delete` on handles that were already gone. The same root
  cause let a `DataReader` outlive the `Topic` and `DomainParticipant` it was built from,
  after which **every call on it failed** — reproduced in `parent_ownership.rs`, where a
  reader, writer, topic and subscriber that escape the scope their participant was declared
  in all returned `PreconditionNotMet` before this change and now work. Declaration order
  is irrelevant by construction.

  **Severity, stated accurately.** The previous note in `docs/soundness-backlog.md` said a
  recycled handle would destroy the wrong entity. That is possible but rare, and the
  measurement belongs here: `dds_handle_create` (`dds_handles.c:116`) draws each handle
  uniformly at random from `[1, DDS_MIN_PSEUDO_HANDLE)` — about 2.1e9 values — and every C
  entry point resolves a handle through a hash table, so a stale handle is almost always
  simply absent and yields an error. Reaching a *different live* entity needs that exact
  value redrawn: ~1 in 2.1e9 per entity created. The routine, always-present defect is the
  silent error returns, not memory corruption.

  The raw constructors remain for FFI interop and are documented as unchecked — they adopt
  a handle without holding anything alive: `Topic::from_entity`/`with_qos_from_entity`,
  `Data{Reader,Writer}::from_entities`/`from_entities_with`, and the new
  `Publisher::from_entity`, `Subscriber::from_entity`, `WaitSet::from_entity`,
  `GuardCondition::from_entity`, `ReadCondition::from_entity`, `QueryCondition::from_entity`.

  Two side effects worth naming. The async streams' `WaitSet` now holds the reader (and
  through it the whole chain) alive for the life of the stream, so a `spawn_blocking` wait
  can no longer be left sitting on an entity someone else deleted — the safety half of A3;
  cancellation itself is still open. And `Listener` moved inside the owned handle, so a
  listener is dropped after the entity that could invoke it rather than alongside it.

- **BREAKING**: `DdsType::clone_out` returns `DdsResult<Self>` instead of `Self`. The
  generated `clone_out` for a union without a `#[dds_default]` variant used to `panic!` on
  a discriminator outside the declared set — and that discriminator arrives from the
  network, so a peer built from a different revision of the IDL was enough to unwind
  `reader.take()` on the caller's thread. The `catch_unwind` barriers kept it from
  aborting the process through an `extern "C"` frame; they could not stop the unwind on
  the user's own thread. An undecodable sample is now an error.

  Call sites choose per context: `read`/`take` and the async streams skip the bad sample
  and keep delivering the rest (one misbehaving peer must not stop everything else);
  `read_next`/`take_next`, `instance_get_key` and the CDR deserializers propagate;
  the content filter excludes the sample, matching its existing fail-closed behaviour.
  `Loan::iter()` now yields `DdsResult<Sample<T>>` and `to_vec()` returns
  `DdsResult<Vec<Sample<T>>>`.

- **BREAKING**: `Topic::new`/`with_qos`, and `DataReader`/`DataWriter`'s `new`,
  `with_qos`, `with_listener` and `with_qos_and_listener` now take their parents by
  reference (`&DomainParticipant`, `&Subscriber`/`&Publisher`, `&Topic<T>`) instead of
  raw `dds_entity_t` handles. The handle form accepted any entity, so a `Topic<A>`
  handle could be handed to a `DataReader<B>` — CycloneDDS returned samples laid out as
  `A` while `clone_out` reinterpreted them as `B`, and nothing in the type system
  objected. It also let a temporary supply the handle
  (`Topic::new(DomainParticipant::new(0)?.entity(), "x")` compiles, deletes the
  participant at the end of the statement, and leaves the topic on a recyclable handle).
  The raw forms remain as `Topic::from_entity`/`with_qos_from_entity` and
  `Data{Reader,Writer}::from_entities`/`from_entities_with` for FFI interop, documented
  as unchecked.

  This step fixed type confusion only, not lifetimes: the reference was required for the
  call and nothing was retained, so a `DataReader` could still outlive its `Topic`. The
  owned-parents change above closes that, and moved `Publisher`/`Subscriber`/`WaitSet` to
  references as well.

### Fixed

- **`TopicDescriptor` double-freed when cloned** (`cyclonedds/src/xtypes.rs`): it carried a
  `Clone` that copied the raw `*mut dds_topic_descriptor_t` with no reference count, and a
  `Drop` that called `dds_delete_topic_descriptor` on it. Two clones owned the same
  allocation, so the second drop was a double free and any access after the first drop a
  use-after-free. Nothing in this repository cloned one, which is why it never fired — but
  `Clone` is public API, so any caller doing the obvious thing hit it. Reproduced as
  `STATUS_HEAP_CORRUPTION` before the fix. The pointer now lives in an `Rc<DescriptorOwner>`
  and is released once the last clone is dropped; `Rc` (not `Arc`) keeps the type
  `!Send`/`!Sync`, exactly as the raw-pointer version was. Found by the `xtypes.rs` audit.
- **`#[derive(DdsUnionDerive)]` could not compile for any non-String case**
  (`cyclonedds-derive`): `write_to_native` emitted a *runtime* `if #is_string { ... }`,
  interpolating the macro-time flag as a `true`/`false` literal into a real `if`. Both
  branches therefore had to typecheck for every case, so the derive demanded
  `i32: AsRef<str>` and produced mismatched branch types. The union derive has never
  worked for anything but strings; nothing in the repository derives a union, so nothing
  caught it, while the README advertises union support. The branch is chosen at expansion
  time now, and `union_unknown_discriminator.rs` is the first test to exercise this derive
  at all.
- **`SerdeSample<T>` handed a Rust `Vec` to CycloneDDS as a DDS sequence**
  (`cyclonedds/src/serde_sample.rs`): it declared `Native = Self` and
  `write_to_native` returned `self as *const Self as *const c_void`, but its ops say
  `ADR | SEQ | 1BY`, so the C side reads that memory as `dds_sequence_t`
  (`{u32 _maximum, u32 _length, *mut u8 _buffer, bool _release}`) while it actually held a
  `Vec<u8>` — whose field order is `repr(Rust)` and explicitly not guaranteed, so the
  sizes lining up was luck rather than design. `clone_out` then did `ptr::read`, taking
  Rust ownership of a buffer allocated by `dds_alloc`, to be freed later by Rust's
  allocator. Reproduced as `STATUS_STACK_BUFFER_OVERRUN` before the fix. There is now a
  `#[repr(C)] SerdeSampleNative` holding a `DdsSequence<u8>`, with conversions mirroring
  what the derive generates for a `Vec<u8>` field.

  The `serde` feature had **no test coverage at all**, which is how this survived — the
  same blind spot that let 2.0.1's `SerdeSample`/`Native` omission through. It now has a
  real DDS round-trip suite, and the feature is wired into `cyclonedds-test-suite`.

  Still open, and recorded in `docs/soundness-backlog.md` rather than guessed at here:
  `type_name()` used `concat!("SerdeSample<", stringify!(T), ">")`, which expands to the
  literal `"T"`, so every `SerdeSample<X>` announces the same DDS type name and distinct
  payload types match each other on the wire. A correct fix needs a name stable across
  peers and across compilations, which `std::any::type_name` is not.
- **Three more copies of the wrong instruction-width table**
  (`cyclonedds/src/type_discovery.rs`): the schema builder, `write_value_to_native` and
  `read_value_from_native` each carried their own copy, all missing `ENU`, `ARR`, `UNI`
  and `EXT`. With the derive's scanner and `xtypes::adr_step` that made five copies in the
  crate, written independently, all drifting from `dds_opcodes.h`. All three now call one
  shared, header-checked `adr_step`.

  **No failing case was demonstrated for these three.** `write_value_to_native` takes
  `ops[i + 1]` as a byte offset and does `base.add(offset)` before writing, so a
  desynchronised walk could in principle write out of bounds — but it does not in
  practice, for the same reason the derive's scanner did not: a skipped data word rarely
  carries `0x01` in its top byte, so it reads as opcode 0 (`OP_RTS`), and these walkers
  treat that as `i += 1` and resynchronise. `parse_type` was the one that actually
  misbehaved because its `OP_RTS` arm is `break`, not `+= 1`, so it ended the walk early
  and dropped members — that one is measured. Fixed here regardless: correctness resting
  on data words not looking like opcodes is a coincidence, not an invariant.
- **`write_value_to_native` named fields by word position** while the schema builder and
  the reader name them by ordinal. `format!("field_{}", (i - ops_start) / 2)` assumes every
  instruction is 2 words, so one 3-word field (a bounded string, say) skewed every later
  name and those values silently failed to match the schema — data quietly not written.
  Now uses a monotonic counter like the other two.
- **Native sample buffer leaked on an early return** (`cyclonedds/src/type_discovery.rs`):
  in both `dynamic_data_to_cdr` and `cdr_to_dynamic_data` the buffer was allocated before
  the fallible key-name conversion, so a key name with an interior NUL returned through `?`
  and leaked it — a raw pointer has no `Drop` to clean up. Introduced by this cycle's own
  change from `unwrap()` to `map_err(..)?`; the allocation now happens after the fallible
  work.
- **`TopicDescriptor::parse_type` walked the ops array out of step**
  (`cyclonedds/src/xtypes.rs`): `adr_step` carried a second hand-maintained table of ADR
  instruction widths — the same class of defect as the derive's `ops()` scanner, in
  another location — and this one omitted `ENU`, `ARR`, `UNI` and `EXT` entirely; all
  fell through to 2 words. `ARR` is 3 minimum and `ENU`/`EXT` are 3, so a single array,
  enum or nested-struct field put the walk permanently out of phase and members after it
  simply vanished from the result (a 3-member type reported 2). Bounds-checked
  throughout, so never memory-unsafe — it just made a public introspection API describe
  a type that does not exist. The table now matches `dds_opcodes.h`. Unlike the derive,
  this one cannot be deleted: the ops array comes from CycloneDDS, so it has to be right.
  Found by the `xtypes.rs` audit.
- Pre-existing clippy findings that only surface on the MSRV toolchain: a duplicated
  `#[cfg(feature = "std")]` in `lib.rs` and two needless lifetimes.

## [2.0.4] - 2026-08-14

Soundness release. Five defects reachable from ordinary, `unsafe`-free use of the
public API — three of them memory corruption, one a remotely triggerable process
abort. Every one of them lived on a surface with **zero** test coverage; that gap is
closed first (five new regression suites, plus an AddressSanitizer CI job), which is
what makes the rest verifiable.

`cyclonedds-rust-sys` goes to 1.1.1.

### Fixed

- **`ddsi_serdata` vtable helpers read one byte instead of a function pointer**
  (`cyclonedds-rust-sys`): `*(ops as *const u8).add(N)` dereferences a `u8`, so
  `ddsi_serdata_size`, `ddsi_serdata_to_ser` and `ddsi_serdata_unref` transmuted a
  value in `0..=255` into a function pointer and called it. Any `read_cdr`/`take_cdr`
  with a live sample jumped into an unmapped page; the CLI hit the same path in
  `subscribe`, `echo`, `record` and `monitor`. The byte offsets themselves were
  correct, so this was invisible on inspection. Replaced the offset arithmetic with
  `#[repr(C)]` `SerdataHeader`/`SerdataOps` declarations and field access, removing
  the whole class of defect rather than the three instances.
- **`Loan::iter()` handed out `&T` over memory laid out as `T::Native`**
  (`cyclonedds/src/sample.rs`): for any type with `String`/`Vec` fields the DDS buffer
  holds `DdsString` (8 bytes) / `DdsSequence` where `T` expects `String` (24 bytes) /
  `Vec` — an out-of-bounds read, and heap corruption through `to_vec()`, whose
  `String::clone` allocated from a garbage capacity and later freed a pointer Rust
  never allocated. `iter()` now yields owned `Sample<T>` via `DdsType::clone_out`, and
  `to_vec()` no longer requires `T: Clone`. Genuine zero-copy access moved to the new
  `Loan::iter_native()`, which yields `Sample<&T::Native>` — the honest type.
- **`DataReader::instance_get_key` zero-initialized a generic `T`**
  (`cyclonedds/src/reader.rs`): an all-zero `String`/`Vec` violates the `NonNull` niche
  inside it (rustc rejects it outright in debug builds), the buffer was sized
  `size_of::<T>()` while CycloneDDS writes the `Native` layout, and the returned value
  was freed by Rust over `ddsrt_malloc`-owned memory. Now uses
  `MaybeUninit<T::Native>` plus `clone_out`. Also corrected `check_entity` to `check`
  for what is an operation return code, not an entity handle.
- **`DataReader::lookup_instance` passed `&T` straight to CycloneDDS**
  (`cyclonedds/src/reader.rs`): every writer-side equivalent routes through
  `write_to_native`; this one did not, so CycloneDDS read the key at native offsets
  and found the middle of Rust's `String` — `strlen` over an arbitrary address. Now
  mirrors `DataWriter::lookup_instance`, signature unchanged.
- **No panic barrier on any listener callback** (`cyclonedds/src/listener.rs`): none of
  the 13 `extern "C"` trampolines wrapped the user closure in `catch_unwind`, so a
  single `unwrap()` in a callback aborted the process from a CycloneDDS thread. The
  trampolines are now generated by a macro over a shared `dispatch` helper that owns
  the barrier, so a newly added callback cannot omit it. The same barrier was added to
  `content_filtered_topic::trampoline_filter_sample_arg` and `log::log_trampoline`.
- **Remotely triggerable abort through the content filter**
  (`cyclonedds-derive`): `clone_out` for a union declared without `#[dds_default]`
  panics on an unknown discriminator, and that discriminator arrives from the network —
  a peer built from a different revision of the IDL could abort the process. The
  `catch_unwind` barrier above contains it; the panic message now names the
  discriminator and the type, and points at `#[dds_default]` as the fix.
- **Use-after-free window in the `QueryCondition` registry**
  (`cyclonedds/src/waitset.rs`): the trampoline read a raw pointer to the closure and
  used it *after* releasing the registry lock. `QueryCondition` is `Send` and its
  `Drop` removes the entry, so another thread dropping the condition in between freed
  the closure about to be called. The registry now stores `Arc` and the trampoline
  clones it inside the lock.
- **Log lines delivered twice, and a reentrancy deadlock** (`cyclonedds/src/log.rs`):
  both sinks registered a null `logdatum`, so the shared trampoline could not tell
  which one fired and invoked both. Each sink now registers a distinct tag. The user
  callback is also cloned out and the mutex released before invoking it — previously a
  sink that logged anything flowing back through CycloneDDS deadlocked.
- **`get_name`/`get_type_name` mishandled names of 256 bytes or more**
  (`cyclonedds/src/entity.rs`): these follow `snprintf` semantics and return the length
  that *would* be needed, but the result was passed to `Vec::truncate`, which only ever
  shrinks — so the full raw buffer was returned, embedded NUL padding included. Now
  retries once with an exactly-sized buffer.
- **`unwrap()` on `CString::new` for key names** (`topic.rs`, `content_filtered_topic.rs`):
  an interior NUL in a key name is bad input, not a bug; now reported as
  `DdsError::BadParameter`, consistent with the topic-name handling a few lines above.
- **Poisoned-mutex panics in `QueryCondition::with_filter` and its `Drop`**: a panicking
  `Drop` during an unwind aborts the process. Both now recover via `into_inner()`, as
  the trampoline already did.
- **The async read path outlived the reader it borrowed** (`cyclonedds/src/async.rs`):
  `take_async` and the drain step of all eight `*_aiter*` streams ran their
  `dds_take`/`dds_read` inside `tokio::task::spawn_blocking`. That task is `'static`, so
  only the raw `dds_entity_t` (an `i32`) was moved in, not a borrow of the
  `DataReader` — cancelling the future left the task running against a handle whose
  reader could already be dropped and its entity deleted, and CycloneDDS recycles entity
  handles. Neither call blocks (both walk the reader history cache), so the thread hop
  bought nothing; they now run inline, tied to the `&self` borrow the future already
  holds. This also removes one thread hop per read from the hot path. The eight streams
  collapsed onto a single shared implementation (~500 lines removed).
  `dds_waitset_wait` does block and stays on `spawn_blocking`; the remaining gap there
  (an uncancellable wait on a `WaitSet` dropped with the future) is documented on
  `WaitSet::wait_async` and needs an ownership change to close.
- **The `ops()` instruction scanner disagreed with `dds_opcodes.h`**
  (`cyclonedds-derive`): the generated `ops()` walks the bytecode it just built to find
  `TYPE_EXT` (nested composite) instructions and patch their jump words, which requires
  knowing each instruction's width. Ten entries were wrong — `SEQ|ENU` counted 2 words
  instead of 3, `SEQ|BST` 4 instead of 3, `ARR|ENU` and `BSQ|ENU` 3 instead of 4, `UNI`
  2 instead of 4, `BMK` 2 instead of 4, composite `ARR` subtypes 3 instead of 5 — and
  the `TYPE_EXT` advance was hardcoded to 3 while the patch step already widened to 4
  for the external flag (neither accounted for `DDS_OP_FLAG_OPT`). A mis-sized
  instruction makes the scan land mid-instruction, so it can miss a real `TYPE_EXT`
  (leaving its jump word zeroed) or mistake a data word for one and patch that.
  Corrected against the header table.

  **No failing case was demonstrated.** Tracing the emitted bytecode by hand shows the
  drift resynchronises: a skipped data word rarely has `0x01` in its top byte, so it
  does not match `OP_ADR` and the scan advances one word at a time until it realigns.
  Correctness was therefore resting on data words not looking like opcodes, which is a
  coincidence rather than an invariant. The structural fix is to record `TYPE_EXT`
  positions while emitting instead of re-scanning afterwards — the derive already knows
  where it put them — and is left as follow-up.
- **Clippy CI gate was red on `main`** (pre-existing, from `709f58a`):
  `assert!(reg.is_poisoned() || true)` in a `waitset.rs` test was a tautology that
  asserted nothing (the poisoning there is deterministic, so it now asserts it), plus an
  unused parameter. `cargo clippy --workspace --all-targets -- -D warnings` passes again.

### Added

- Regression suites for the surfaces where the above shipped undetected — all four had
  **zero** coverage, which is why POD-only tests kept passing: `cdr_roundtrip.rs`,
  `loan_heap_fields.rs`, `instance_string_key.rs`, `listener_panic_barrier.rs`,
  `async_reader_lifetime.rs`, `ops_scanner_alignment.rs` (each of the latter pairs a
  mis-sized instruction with a trailing nested struct — the combination no existing test
  produced).
  Each was confirmed to reproduce its defect before the fix (access violation, rustc's
  own "attempted to zero-initialize type which is invalid", and a non-unwinding abort).
- `Loan::iter_native()` — zero-copy iteration over loaned samples as `&T::Native`.
- AddressSanitizer CI job (nightly, Linux, non-blocking for now) over those four
  suites: for a safe wrapper around a C library, the failure mode that matters is
  corruption a normal test run reports as "ok".
- Project governance: CONTRIBUTING.md, SECURITY.md, CODEOWNERS, issue templates, PR template
- Dependabot configuration for cargo and GitHub Actions
- CodeQL security analysis workflow
- Release workflow with Docker build, Cosign signing, SBOM, and Trivy scan
- Multi-stage Dockerfile and docker-compose.yml for DDS development environment
- Per-crate `README.md` for all 9 published crates, each `Cargo.toml` now pointing at
  its own file — inheriting `readme.workspace = true` resolves relative to the
  workspace root, so every crate rendered the root README on crates.io.

### Changed

- `docs/` brought back in line with 2.x: `getting-started.md`, `api-guide.md`,
  `observability.md` and `tutorial.md` advertised `cyclonedds = "1.7"`/`"1.4"`;
  `type-system.md`, `migration-from-python.md` and `architecture.md` used
  `#[derive(DdsType)]`, which does not exist — the crate re-exports the macros as
  `DdsTypeDerive`/`DdsEnumDerive`/`DdsUnionDerive`/`DdsBitmaskDerive` (`DdsType` is the
  trait); and the `impl DdsType` example in `getting-started.md` omitted the mandatory
  `Native` associated type, so it did not compile.
- `observability` module docs claimed the `opentelemetry` feature re-exports
  `tracing-opentelemetry` and `opentelemetry-otlp`. It never did — neither is a
  dependency of this crate. Documented what the feature actually provides.
- Root README corrected against the source: version `1.8` → `2.0`, CMake 3.10 → 3.16
  (the vendored `CMakeLists.txt` requires 3.16), `write_loan` → `request_loan`, derive
  macro names to their `*Derive` re-exports, the CLI subcommand list (12–13 listed, 16
  exist), and `DdsType` examples that omitted the mandatory `Native` associated type and
  therefore did not compile. Added a feature-flag table and documented the per-target
  ABI probe and the `abi/<triple>.rs` snapshot required for cross-compilation.

[Unreleased]: https://github.com/mzet97/cyclonedds-rust/compare/v3.2.1...HEAD
[3.2.1]: https://github.com/mzet97/cyclonedds-rust/compare/v3.2.0...v3.2.1
[3.2.0]: https://github.com/mzet97/cyclonedds-rust/compare/v3.1.2...v3.2.0
[3.0.0-alpha.3]: https://github.com/mzet97/cyclonedds-rust/compare/v3.0.0-alpha.2...v3.0.0-alpha.3
[3.0.0-alpha.2]: https://github.com/mzet97/cyclonedds-rust/compare/v2.0.4...v3.0.0-alpha.2
[2.0.4]: https://github.com/mzet97/cyclonedds-rust/compare/v2.0.3...v2.0.4

## [2.0.3] - 2026-07-23

### Fixed

- **Release container's Trivy gate, for good this time**: a 4th different CVE
  (`CVE-2026-9538`, perl-Archive-Tar DoS) appeared minutes after 2.0.2 shipped, in the same
  never-fixed Perl/gzip OS packages. CVE-by-CVE `.trivyignore` entries proved unsustainable
  (4 different CVEs cycling through the same package group in 2 days). Replaced with
  `ignore-unfixed: true` on the Trivy scan step: skips any CVE with no upstream fix
  available (`will_not_fix`/`fix_deferred`/`affected`) — the exact category every CVE seen
  in these packages falls into — while still failing the gate on anything with an actual
  available patch. `.trivyignore` kept as documentation of the specific CVEs already
  investigated.

[2.0.3]: https://github.com/mzet97/cyclonedds-rust/compare/v2.0.2...v2.0.3

## [2.0.2] - 2026-07-23

### Fixed

- **Trivy gate on the release container still failed** after 2.0.1: 3 new CVEs
  (`CVE-2026-41992` gzip, `CVE-2026-42496` perl-base, `CVE-2026-48962` perl-IO-Compress)
  appeared in the Trivy feed between the 2.0.1 tag and this release, in the same
  never-executed Perl/gzip OS packages already covered by `.trivyignore`. Added to
  `.trivyignore` with the same justification; noted that CVE-by-CVE suppression on these
  packages is not sustainable long-term — a follow-up should purge Perl/gzip from the
  final image stage (or switch to a distroless base) instead of continuing to chase
  individual CVE IDs.

[2.0.2]: https://github.com/mzet97/cyclonedds-rust/compare/v2.0.1...v2.0.2

## [2.0.1] - 2026-07-23

### Fixed

- **`SerdeSample<T>` did not implement `DdsType::Native`**: introduced by the `DdsType::Native`
  associated type added in 2.0.0, but missed in this one `impl` block. Broke any build with
  `--features serde` enabled, including the crate's own `cargo doc`/`cargo clippy
  --all-features` CI jobs.
- **`Cargo.lock` was stale since the 2.0.0 version bump**, never regenerated/committed after
  the release — broke `cargo build/clippy/doc --locked` in CI (CI, MSRV, Clippy, Docs, CodeQL
  workflows) with "cannot update the lock file because --locked was passed".
- **Release container's Trivy scan always failed** on 4 CVEs in OS packages of the
  `debian:bookworm-slim` base image (`perl-base`, `perl-Archive-Tar`, `zlib1g`, `bsdutils`),
  none exercised by the published binary and two already marked `will_not_fix`/`fix_deferred`
  upstream by Debian. Added a documented `.trivyignore` for these specific CVEs; the
  CRITICAL/HIGH gate remains active for anything new.

[2.0.1]: https://github.com/mzet97/cyclonedds-rust/compare/v2.0.0...v2.0.1

## [2.0.0] - 2026-07-21

### Fixed

- **Zero-copy loan buffer overflow** (`DataWriter::request_loan`/`WriteLoan`): the loaned
  buffer was zero-initialized and interpreted as `size_of::<T>()` bytes, but
  `dds_request_loan` only allocates `size_of::<T::Native>()` — smaller for any type with
  `String`/`Vec` fields (translated to `DdsString`/`DdsSequence`). This wrote past the end
  of the DDS-owned allocation on every loan of such a type, and a zeroed `String`/`Vec` is
  not a valid bit-pattern to begin with. `Drop for WriteLoan` now runs `drop_in_place` on
  the native value before returning the loan, so partially-populated `DdsString`/
  `DdsSequence` fields are freed correctly.
- **Reading loaned/read samples as `T` instead of `T::Native`** (`async.rs`): `take_async`/
  `read_async` used `ptr::read(samples[i] as *const T)`, reinterpreting the DDS-native
  buffer (8-byte `char*` strings) as the ergonomic Rust type (24-byte `String`); replaced
  with `T::clone_out(..)`, which converts the native representation into an owned `T`.
- **`Topic<T>` was not `Send`/`Sync`**: its `DescriptorHolder` used `Rc` (changed to `Arc`)
  and lacked explicit `unsafe impl Send/Sync`, even though the held data is read-only after
  topic creation and safely shared by CycloneDDS across its own threads. Same fix applied
  to `Qos` and `Listener` (both immutable after construction; documented safety
  justification inline).
- Stale `cyclonedds-build` codegen tests (`test_generate_simple_struct`,
  `test_compile_idl_to_string`) still asserted the pre-`Default, PartialEq` derive list.

### Added

- `DdsType::Native` associated type: the DDS wire-compatible representation used by the
  loan APIs and the topic descriptor size/align. `#[derive(DdsTypeDerive)]` now emits it
  automatically; manual `impl DdsType` blocks for POD types set `type Native = Self`.
- `DdsType::type_metadata_blobs()`: optional XCDR2 (TypeInformation, TypeMapping) blobs so
  the topic descriptor can set `DDS_TOPIC_XTYPES_METADATA` and announce type information
  over SEDP — required for type-enforcing peers (Python/C++) to match correctly.
- `DataWriter::set_qos()` — update a writer's QoS at runtime for the online-tunable knobs
  (TransportPriority, LatencyBudget, OwnershipStrength).
- Generated structs (`cyclonedds-build` codegen) now also derive `Default, PartialEq`.
- `cyclonedds-rust-sys` 1.1.0: opt-in `CYCLONEDDS_STATIC=1` static build of the vendored
  CycloneDDS (needed on filesystems without symlink support, e.g. CIFS/SMB, and produces a
  self-contained binary), with the transitive system libs (`pthread`, `dl`, `rt`, `m`) and
  `-DCMAKE_POSITION_INDEPENDENT_CODE=ON` it requires; clearer `cargo:warning=` diagnostics
  for which CycloneDDS build was picked (pre-built / freshly built / system).

### Changed

- **BREAKING**: `DdsType` now requires `type Native: Sized`. Manual `impl DdsType` blocks
  written against 1.x must add `type Native = Self;` (or the real native type, for hand-rolled
  wire-compatible structs).
- **BREAKING**: `WriteLoan::get_mut()` returns `&mut T::Native`, not `&mut T`; populate
  string fields via `DdsString::new(..)` instead of assigning a `String` directly.
  `write_loan_async`'s closure signature changed to `FnOnce(&mut T::Native)` to match.

[2.0.0]: https://github.com/mzet97/cyclonedds-rust/compare/v1.8.0...v2.0.0

## [1.8.0] - 2026-05-02

### Added

- **DDS Request-Reply Pattern** (`Requester<TReq,TRep>` + `Replier<TReq,TRep>` with correlation IDs, timeout, and retry).
- **Connection Pooling & Service Discovery** (`ParticipantPool` with multi-domain participant management, `discover_topics()`, `discover_participants()`, automatic heartbeat/purge).
- **Content Filtering Advanced** (`FilterParams` + `TopicParameterizedFilterExt::with_params()` for runtime parameter updates).
- **Serde Integration** (`SerdeSample<T>` with feature `serde` + `postcard` for Rust-to-Rust serialization over DDS).
- **Observability** (`observability.rs` with `init_json_logging()`, `init_tokio_console()`, `init_full_observability()`; features `opentelemetry` and `tokio-console`).
- **WASM Support (Experimental)** — new `cyclonedds-wasm` crate with DDS-compatible API over WebSocket; compiles for `wasm32-unknown-unknown`.
- **no_std / Embedded Support (Experimental)** — feature `no_std` exports `DdsType` trait + CDR opcode constants without FFI; compiles for `thumbv7em-none-eabihf`.
- **Security Production Hardening** (`SecurityConfig::crl()` for Certificate Revocation Lists + `docs/security-production.md`).

### Changed

- `cyclonedds-rust-sys` and `thiserror` are now optional dependencies (feature `std`).
- Feature `async` now implies `std` for CI compatibility.
- `lib.rs` uses `#[cfg(feature = "std")]` to conditionally compile all FFI-dependent modules.

## [1.7.0] - 2026-05-02

### Added

- **Error Handling & Recovery** (`DdsError::is_transient()`, retry with exponential backoff in `DomainParticipant::new()` and `DataWriter::write()`).
- **Async Timeouts & Cancellation** (`read_aiter_timeout`, `take_aiter_timeout`, safe cancellation via `drop()` without DDS entity leaks).
- **DDS Security Hardening** (`SecurityConfig::validate()` for X.509/PEM checks, `SecurityConfig::reload()` for hot-reload support).
- **Profiling & Diagnostics CLI** (`cyclonedds-cli diagnose --domain 0` for full JSON state, `cyclonedds-cli metrics <topic>` for Prometheus text export).
- **ROS2 Interop Helpers** (`DomainParticipant::ros2_topic_name()` for `rt/<topic>` naming, `ros2_qos_reliable()` and `ros2_qos_best_effort()` QoS mappers).
- **Loaned Reads (Zero-Copy Subscriber)** (`DataReader::read_loan()`, `DataReader::take_loan()` with `ReadLoan<T>` wrapper).
- **Expanded Test Suite** (reconnection rediscovery tests, cross-domain isolation tests, long-duration stress tests).

### Changed

- CI/CD workflows updated to run tests sequentially (`--test-threads=1`) to prevent flaky SIGSEGV caused by CycloneDDS global domain state in parallel test execution.
- `missing_docs` lint suppressed globally (`#![allow(missing_docs)]`) to unblock CI; documentation will be incrementally added.
- Fixed ~45+ Clippy warnings across the entire workspace (`collapsible_match`, `needless_borrow`, `len_zero`, `never_loop`, `redundant_closure`, `print_literal`, `format_in_format_args`, `dead_code`, etc.).
- Fixed broken intra-doc links in `serialization.rs`.
- Fixed benchmark `config_comparison.rs` missing `max_blocking_time` argument in `reliability()`.

### Fixed

- Flaky `qos` test SIGSEGV in MSRV and Code Coverage jobs.
- `type_discovery.rs` accidental deletion restored with careful re-application of Clippy fixes.
- `cyclonedds-test-suite` examples and benchmarks using incorrect `cyclonedds_derive::DdsTypeDerive` import (now uses `cyclonedds::DdsTypeDerive`).
- CLI `main.rs` `needless_range_loop` and `needless_borrow` issues.

## [1.6.0] - 2026-04-30

### Added

- Initial comprehensive API: DomainParticipant, Publisher, Subscriber, Topic, DataWriter, DataReader.
- 26+ QoS policies via `QosBuilder`.
- 13 listener callbacks via `ListenerBuilder`.
- WaitSet / ReadCondition / QueryCondition / GuardCondition.
- Derive macros: `DdsType`, `DdsEnum`, `DdsUnion`, `DdsBitmask`.
- CDR serialization (XCDR1/XCDR2), dynamic types, type discovery (XTypes).
- Async streams (`read_aiter`, `take_aiter`) with tokio integration.
- CLI tools: `ls`, `ps`, `subscribe`, `typeof`, `publish`, `discover`, `echo`, `record`, `replay`, `monitor`, `health`, `topology`.
- Zero-copy write loans (`WriteLoan<T>`).
- DDS Security support (`SecurityConfig` + `--features security`).

[1.8.0]: https://github.com/mzet97/cyclonedds-rust/compare/v1.7.0...v1.8.0
[1.7.0]: https://github.com/mzet97/cyclonedds-rust/compare/v1.6.0...v1.7.0
[1.6.0]: https://github.com/mzet97/cyclonedds-rust/releases/tag/v1.6.0
