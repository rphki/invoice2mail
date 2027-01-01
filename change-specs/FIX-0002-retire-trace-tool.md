---
status: implemented
updated: 2027-01-01
---

# FIX-0002: Retire the trace tool

- **Type:** Fix

## Summary

Remove the optional Papermill Chromium recorder ahead of [IM-0007](IM-0007-invoice-download.md). Invoice downloads continue to use the existing HTTP clients.

## Motivation

The full dependency audit reports eight advisories for zip 8.6.0 via chromiumoxide_fetcher. Only the recorder needs that dependency chain. The local default audit previously excluded the trace feature while GitHub checked all features.

## Scope and behaviour

Remove the binary, Cargo feature and trace-only dependencies. Refresh the lockfile, enable all features in the local audit and remove obsolete build instructions. Keep the existing application commands and provider clients unchanged.

## Privacy and security

Do not record portal traffic or handle real account data. The [architecture notes](../ARCHITECTURE.md#why-we-retired-the-trace-tool) preserve the source history and the review required before any reuse.

## Acceptance criteria

- Cargo exposes no trace feature or recorder target. The lockfile contains neither chromiumoxide nor zip.
- Formatting, Clippy, tests and the full local and GitHub dependency audits pass with [FIX-0001](FIX-0001-platform-credential-stores.md) applied.
- The original recorder and manifest remain accessible in the inherited Git history.
