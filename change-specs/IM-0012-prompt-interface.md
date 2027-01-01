---
status: implemented
updated: 2027-01-01
---

# IM-0012: Prompts independent of the terminal

- **Type:** Change
- **Previous step:** [IM-0011](IM-0011-finalize-invoice2mail.md)
- **Next step:** [IM-0013](IM-0013-structured-results.md)

## Summary

The caller supplies the way to ask the user for a password, an SMS code or a confirmation. The command line keeps asking in the terminal.

## Motivation

A desktop app is planned on top of the same code. Until now, credentials, O2 sign-in and the SMTP client opened terminal prompts themselves, and a missing terminal meant that a run was unattended. A click in an app would have been treated like a scheduled job.

## Scope

One interface for all questions, passed in from `main.rs`. Not included: the app itself, a split into several crates and writing the configuration.

## Behaviour

Unchanged for the command line, except that the SMS prompt names the configured account instead of `o2`. With two O2 accounts it was unclear which code was expected.

## Technical approach

`src/prompt.rs` defines the trait `Prompt` with `secret` and `confirm`. Both are asynchronous, so that a caller can wait for a window without blocking the runtime. `src/tty.rs` implements it for the terminal.

Everything that may ask receives `Option<&dyn Prompt>`. `None` means unattended. This one value controls prompts, SMS requests, the 30-second keyring limit and the failure notification, so they cannot disagree.

## Privacy and security

Answers stay in `SecretString`. A question names the account at most. An unattended run never asks and never requests an SMS, as before.

## Acceptance criteria

- No module outside `tty.rs` uses `inquire` or checks for a terminal. Only `main.rs` decides whether a run is attended.
- The tests for prompts, replacements, SMS blocking and notifications use a prompt supplied by the test.

## Doc updates

`ARCHITECTURE.md`, `SPEC.md` (unattended runs).
