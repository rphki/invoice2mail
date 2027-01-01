---
status: proposed
updated: 2027-01-01
---

# IM-0011: Finalize invoice2mail

- **Type:** Change
- **Previous step:** [IM-0010](IM-0010-scheduled-execution.md)
- **Target:** [invoice2mail specification](../SPEC.md)

## Summary

Make the completed desktop workflow understandable and verify it against the full product specification.

## Motivation

Users need a reliable first run, a clear way to recover from failures, and accurate information about what has been verified on each platform.

## Scope

Finish public documentation, remove obsolete dependencies and active Papermill instructions, and review all acceptance criteria. Preserve attribution, license text, and historical records. No version bump, tag, draft release, publication, Docker packaging, or new providers.

## Behaviour

Document installation, configuration, interactive first use, account filters, previews, review before first send, and routine scheduling. Include macOS LaunchAgent, Windows Task Scheduler while logged on, and Linux systemd user timer examples. Cover keyring access, SMS prompts, archive backups, SQLite WAL files, restoration risks, and manual resolution.

## Technical approach

Map every scenario in section 8 of SPEC.md to a test or explicit manual verification. Record gaps and unverified platforms. Check the CLI against the example configuration, help text and actual binary name. Review the inherited `chrono` advisory decision from IM-0001. Document any remaining maintenance decision rather than silently expanding the rewrite.

Run the full local checks. Propose the manual three-system checks for approval. Smoke-test built executables on compatible systems when available. Follow WORKFLOW.md for any separately requested release.

## Privacy and security

Use invented examples and local test doubles. Keep credentials, invoices, local paths and account details out of public output. Real-account tests, SMS requests and external mail require explicit permission.

## Acceptance criteria

- A new user can follow the documented first-run and recovery sequence with the correct commands.
- All acceptance scenarios have evidence or a clearly identified verification gap. Do not claim release readiness while required checks are outstanding.
- The public project description, executable name, examples, and platform support agree.
- Audit decisions, upstream attribution and license notices remain documented. No version change or release is triggered.

## Doc updates

Update `README.md`, `ARCHITECTURE.md`, `STATUS.md`, `AGENTS.md`, `SECURITY.md`, `WORKFLOW.md` and `CHANGELOG.md` as applicable. Replace stale pre-rewrite statements in `SPEC.md` only once the behavior is implemented.
