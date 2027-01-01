---
status: implemented
updated: 2027-01-01
---

# IM-0013: Results as data

- **Type:** Change
- **Previous step:** [IM-0012](IM-0012-prompt-interface.md)
- **Next step:** [IM-0014](IM-0014-run-history.md)

## Summary

Every command returns its result as data. A separate console layer turns it into text.

## Motivation

The planned desktop app needs the same results as the command line. Reading them back from printed text would be fragile. [IM-0014](IM-0014-run-history.md) also needs them to save a run.

## Scope

`run`, `download`, `send`, `status`, `outbox`, `resolve`, `resend` and `test-mail`. Not included: a machine-readable output format such as JSON for the command line.

## Behaviour

The printed text stays the same in content. The totals for downloads and deliveries now appear together at the end.

## Technical approach

`results.rs` holds the types. A run takes minutes, so `Updates` are passed to a listener as they happen. The same updates build the `RunResult` that is returned at the end. This keeps the live output and the final result consistent.

`console.rs` is the only module of the application that prints. `main.rs` prints errors that end a command, and `shutdown.rs` confirms an interrupt.

## Privacy and security

Results carry the same sanitized reasons as the previous output.

## Acceptance criteria

- No module besides `console.rs`, `tty.rs`, `shutdown.rs` and `main.rs` prints.
- Exit codes are unchanged.
- Tests check returned results instead of only success or failure.

## Doc updates

`ARCHITECTURE.md`.
