---
status: implemented
updated: 2027-01-01
---

# IM-0004: Application configuration

- **Type:** Change
- **Previous step:** [IM-0003](IM-0003-credentials-authentication.md)
- **Next step:** [IM-0005](IM-0005-invoice-state.md)
- **Target:** [invoice2mail specification](../SPEC.md)

## Summary

Define the invoice2mail TOML format and command-line arguments independently of the inherited wizard.

## Motivation

A single read-only file should describe what to archive and which accounts may send mail. Invalid input should fail before any portal access.

## Scope

Implement and test the new parser, path resolution, command definitions, and validation. Keep the existing executable active through IM-0006. Command execution belongs to later steps.

## Behaviour

Support `--config`, `--account`, and `--dry-run` for the commands specified in section 3 of SPEC.md. Resolve global and per-account `since` as fixed inclusive dates. Require stable unique account names, supported providers, usernames, and explicit `send_mail` values.

Require complete mail settings for mail-enabled accounts and `test-mail`. Validate TLS mode, port and single addresses. Default `notify` to `from`. Report configuration and usage errors with exit code 2.

## Technical approach

Use the existing TOML parser. Reject duplicate keys and unknown fields. Resolve platform directories, XDG overrides, `~/`, relative paths based on the configuration file, and the optional `state` path. Parse the documented example in tests. Keep new command parsing separate from switching the application entry point in IM-0007.

## Privacy and security

Reject password fields. Do not rewrite configuration or echo entire input lines in diagnostics. Keep real account data out of examples.

## Decision

Reject the configuration if the effective notification address equals the invoice inbox, including when `notify` defaults to `from`. Request a distinct `notify` address.

## Acceptance criteria

- The SPEC.md example parses with the intended account overrides. A global date is optional when every account supplies one.
- Invalid dates, duplicate names, missing flags, unknown fields, and incomplete SMTP settings fail before side effects.
- Archive-only configurations work without mail settings.
- Tests cover Linux, macOS, and Windows path rules, account filters, and invalid command combinations.

## Doc updates

Add an example TOML file with fictional data and update `ARCHITECTURE.md`. Keep example values consistent with `SPEC.md`.

## Implementation notes

The parser is compiled in tests until IM-0007. The [example](../config.example.toml) matches the TOML block in SPEC.md. Mailbox validation supports single bare ASCII addresses with a dotted domain. Platform path tests use supplied directory roots. Native Windows drive handling and Linux XDG resolution remain unverified on this macOS development system.
