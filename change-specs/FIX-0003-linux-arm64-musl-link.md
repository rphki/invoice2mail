---
status: implemented
updated: 2027-01-02
---

# FIX-0003: Link the Linux ARM64 musl release

- **Type:** Fix

## Summary

The 0.3.0 release build for `aarch64-unknown-linux-musl` failed at link time. The Linux ARM64 program is produced again. Users see no behaviour change.

## Motivation

Release run 8 compiled the ARM64 musl binary and then stopped with `undefined reference to __aarch64_ldadd4_sync` from vendored `libdbus-sys`. The other release targets succeeded. Without this fix there is no Linux ARM64 archive.

## Cause

GCC on aarch64 defaults to `-moutline-atomics`. The vendored libdbus C code then calls helpers such as `__aarch64_ldadd4_sync`, which live in libgcc. Rust links `*-linux-musl` with `-nodefaultlibs` and does not add libgcc, so the symbol stays unresolved. x86-64 musl does not emit those helpers.

## Scope

Set `CFLAGS_aarch64_unknown_linux_musl=-mno-outline-atomics` for the release build so GCC inlines the atomics. Leave application code, dependencies and the other targets unchanged. Do not link the runner's glibc `libgcc` into the static musl binary.

## Acceptance criteria

- The release workflow builds `aarch64-unknown-linux-musl` with outline atomics disabled for C code.
- `actionlint` accepts the workflow. The workflow itself runs only after merge, on request.

## Local verification

`actionlint` passed. The release workflow itself has not run. Rust checks were not required for this change.

## Doc updates

Record the compiler flag in `WORKFLOW.md` and the failed Linux ARM64 build in `CHANGELOG.md`.
