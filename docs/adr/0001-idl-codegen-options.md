# ADR-0001: Multifile IDL codegen options and opt-in type names

## Status

Proposed

## Context

The built-in `cyclonedds-build` IDL parser and code generator previously handled only
simple, single-file IDL. Shared IDL authored for the C `idlc`/C++ toolchain uses nested
`module` blocks, `#include`/`import`, scoped type references, and `@optional` members.
Supporting it adds public options to `CompileOptions`:

- `include_dirs` for `#include`/`import` search paths;
- `emit_dds_typename` for emitting `#[dds_typename("<scope>::<Name>")]`.

The baseline code generator never emitted `#[dds_typename]`, so generated types registered
their bare Rust struct name. Emitting the scoped IDL name by default would change the
registered DDS type name for existing users and could break communication with existing
peers.

Adding public fields to `CompileOptions` also breaks callers that construct it with an
exhaustive struct literal.

## Decision

Add `include_dirs` and `emit_dds_typename` as public `CompileOptions` fields:

- `include_dirs` defaults to empty.
- `emit_dds_typename` defaults to `false`, preserving the baseline generated type names.
  Callers opt in with `emit_dds_typename: true` or the CLI `--dds-typename` flag.

Document the `CompileOptions` literal break and the `..CompileOptions::default()` migration
in the changelog.

## Consequences

- Existing codegen users keep their current DDS type names unless they opt in.
- Users that need `idlc`/C++ type-name parity enable one option or CLI flag.
- Exhaustive `CompileOptions` literals must add the new fields or use
  `..CompileOptions::default()`.
- Future options can follow the same pattern: additive fields with backward-compatible
  defaults.
