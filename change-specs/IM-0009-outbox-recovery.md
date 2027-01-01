---
status: implemented
updated: 2027-01-01
---

# IM-0009: Outbox and recovery

- **Type:** Feature
- **Previous step:** [IM-0008](IM-0008-smtp-delivery.md)
- **Next step:** [IM-0010](IM-0010-scheduled-execution.md)
- **Target:** [invoice2mail specification](../SPEC.md)

## Summary

Deliver pending invoices from the archive and let users resolve uncertain attempts without contacting a portal.

## Motivation

SQLite and SMTP cannot commit together. A lost acknowledgement must not cause an automatic duplicate.

## Scope

Implement `send`, `send --dry-run`, `resolve ID --sent`, `resolve ID --retry` and `resend ID`. Reuse the state queries, archive checks, and SMTP outcomes. IM-0010 adds combined execution and failure notifications.

## Behaviour

Snapshot eligible pending IDs once, in issue-date and ID order. Apply account filters. Block delivery for missing or disabled accounts, changed recipients, missing files, and checksum mismatches. Show the reason in the outbox. Never redirect queued documents or backfill previously disabled mail.

Resolve only uncertain entries. `--sent` uses the last attempt timestamp or current time if there was no attempt. `--retry` queues a later send. Neither option sends immediately. Resend only a previously sent item, after confirming number and original recipient or passing `--yes`. Preserve the prior success timestamp until the next success.

## Technical approach

Verify and attach the same bytes. After local checks, commit a conditional `pending` to `sending` update affecting exactly one row, increment attempts and record the time. Submit outside the transaction. Store `sent` on final acceptance, `pending` on definite non-acceptance, or `uncertain` on ambiguity. Retain the writer lock. If persistence fails, stop external work and recover leftover `sending` rows on the next writer startup.

## Privacy and security

Use only the stored recipient after checking current authorization. Retain sanitized errors, never message contents. Exercise failure points with a local fake transport.

## Decisions

- **One connection problem ends the attempts.** If connecting or signing in fails, all remaining invoices keep the same reason and stay queued. Nothing was submitted, so `attempts` does not change.
- **Resend checks first.** A missing file, a changed recipient or a disabled account rejects `resend` before the record changes. After the invoice is requeued, a definite failure leaves it pending for the next `send`.
- **No new history.** `send`, `resolve` and `resend` need an existing database and never initialize one.
- **Blocked entries stay visible.** Re-enabling the account or restoring the recipient releases them. There is no command to discard a pending delivery.

## Acceptance criteria

- Every selected invoice is attempted at most once per invocation. A preview never connects or mutates state.
- Definite failure permits a later retry. An interrupted or unconfirmed attempt blocks automatic retry across restarts.
- Recovery with zero attempts supports both manual decisions. Invalid transitions fail without mail.
- Changed files, removed accounts and changed recipients block delivery. Resend processes only the confirmed ID.
- The archive stays unchanged throughout delivery and recovery.

## Doc updates

Update `README.md` with recovery examples and the limits of SMTP confirmation. Update `ARCHITECTURE.md` and `CHANGELOG.md`.
