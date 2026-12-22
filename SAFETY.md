# Unsafe Rust policy

The checked-in inventory is the reviewed record of existing `unsafe`. CI recomputes
it on every pull request and rejects any drift. Per tracked `.rs` file it records:

- `operations`: `unsafe` keywords in code. Comments and string literals do not
  count, so the `// SAFETY:` contract asked for below never moves the inventory.
- `undocumented`: operations with no `safety` comment nearby. A ceiling: it may
  come down, it may not go up.
- `uncaught`: `extern "C"` function definitions whose body never mentions
  `catch_unwind`. A ceiling as well.
- `ffi`: functions declared in `extern "C"` blocks, the native surface.
- `digest`: a hash of the code of every line with an `unsafe` keyword, so that a
  change which keeps every count is still a drift.

A change that genuinely needs new `unsafe` must satisfy all of these rules and
bring the inventory along, in the same review:

- keep the unsafe operation behind the smallest safe API boundary;
- add a nearby `// SAFETY:` contract naming pointer validity, lifetime, aliasing,
  alignment, initialization, ownership, unwind, and thread-safety invariants that apply;
- add a regression test that reaches the public safe API;
- run pure-Rust paths under Miri with strict provenance and both Stacked and Tree
  Borrows; run FFI, loans, callbacks, and Dynamic XTypes under AddressSanitizer;
- run `scripts/ci/check-unsafe-contracts.sh --update` and leave its diff in the
  change: that diff is what a reviewer reads to accept the new `unsafe`.

The contract has to carry the marker. `// SAFETY:` above the operation, or
`/// # Safety` on an `unsafe fn`, is what the gate and every other tool look for;
the same sentence written another way (`// Segurança:`, a paragraph in a design
document) is not a contract to them.

`scripts/ci/check-unsafe-contracts.sh --self-test` runs the gate against fixtures,
one per case it exists for; CI runs it next to the inventory check.

Generated bindgen output is inventoried but is not edited by hand. Its generator,
headers, ABI snapshots, and Windows CRLF normalization remain the review boundary.
