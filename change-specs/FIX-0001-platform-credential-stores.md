---
status: implemented
updated: 2027-01-01
---

# FIX-0001: Select native credential stores directly

- **Type:** Fix

## Summary

Keep the existing OS credential stores and remove the unused asynchronous Linux backend from the dependency graph.

## Motivation

The keyring 4.0.1 wrapper includes both Secret Service implementations. Its unused zbus backend pulls in unmaintained standalone crates flagged by RUSTSEC-2026-0370, RUSTSEC-2026-0371 and RUSTSEC-2026-0372.

## Scope and behaviour

Replace the wrapper with platform-specific dependencies and register the selected store with keyring-core. Preserve lazy initialization, account keys, service names, retry behaviour and the background timeout. No credential migration or audit exception is needed.

## Technical approach

Use the same empty configuration as the former wrapper for macOS Keychain, Windows Credential Manager and Linux Secret Service. Keep the Linux backend's vendored libdbus and Rust crypto features for the existing musl targets.

## Privacy and security

No test should read real credentials or contact a provider. The existing isolated credential and timeout tests cover application policy. Native keyring compatibility requires separate testing in a desktop session.

## Acceptance criteria

- The dependency tree excludes the keyring wrapper and the three flagged crates on all targets.
- Local checks and the manual Linux, macOS and Windows workflow pass without relaxing the audit policy.

## Doc updates

Record the backend selection in ARCHITECTURE.md and the dependency change in CHANGELOG.md.

## Local verification

The lockfile contains 166 fewer package versions and no new ones. The all-target dependency tree excludes the wrapper and the flagged packages. Formatting, Clippy, all 51 tests and cargo deny passed. One initial run failed to reacquire the SQLite writer lock in the recovery test. The isolated test and repeated full runs passed without code changes. The cause remains unconfirmed.
