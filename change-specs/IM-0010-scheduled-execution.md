---
status: implemented
updated: 2027-01-01
---

# IM-0010: Scheduled execution

- **Type:** Feature
- **Previous step:** [IM-0009](IM-0009-outbox-recovery.md)
- **Next step:** [IM-0011](IM-0011-finalize-invoice2mail.md)
- **Target:** [invoice2mail specification](../SPEC.md)

## Summary

Make a single invocation download invoices, process the outbox, and report failures in a signed-in desktop session.

## Motivation

Scheduled work needs a clear outcome even when a portal fails or the user cannot respond to a prompt.

## Scope

Implement the default command, explicit `run`, shared filtering, summaries, interruption handling, and failure notifications for noninteractive `run` and `send`. Scheduling stays with the operating system.

## Behaviour

Run downloads before delivery under one writer lock. Include earlier pending invoices even when a portal failed. Apply `--account` and `--dry-run` consistently to both phases. Print per-account results and totals. Write diagnostics to stderr. Return 0 for success, 1 for operational or unresolved delivery problems in scope, and 2 for usage or configuration errors.

For an eligible unattended failure with mail configured, send one summary to `notify`, defaulting to `from`. Exclude the invoice inbox. Include affected accounts or delivery IDs, safe errors, and recovery commands. Never notify on interactive runs, previews, or `download`.

## Technical approach

Share the command results and lock across both phases. Stop scheduling new work on interruption and preserve recoverable state for in-flight work. Send the summary directly after both phases, outside the outbox. Never retry or recursively notify. A failed notification leaves exit code 1. If a database failure makes further external actions unsafe, stop and report locally.

## Privacy and security

Do not request SMS codes or wait for terminal input in scheduled runs. Attach no invoices to alerts. Omit secrets, raw portal responses, and customer details.

## Decisions

- **Unattended means that standard input is not a terminal.** systemd and launchd provide that. Windows Task Scheduler opens a console window, so the documented task redirects standard input from `NUL`. Otherwise the program would wait for input there and send no notification.
- **A blocked start also notifies.** If the history cannot be opened, nothing external has happened yet, and the message contains only a fixed text. This includes a second run while another one is active.
- **No notification after an unreliable state update or an interrupt.** Both end all external actions.
- **Invoice numbers stay out of the message.** It names accounts, delivery IDs, issue dates, sanitized reasons and commands.

## Acceptance criteria

- Default invocation and explicit run produce identical effects. Filters cover both phases.
- One failing account leaves other accounts and previous pending deliveries eligible.
- An unattended failure produces at most one summary. Failed notification is logged without recursion.
- No dry run changes local state or sends mail. Deliberately queued mail after download is not a failure.
- Tests cover interrupted writes, interrupted sends, lock contention, and exit codes using synthetic fixtures.

## Doc updates

Update `ARCHITECTURE.md`, the command reference and scheduled-run guidance in `README.md`, and `CHANGELOG.md`.
