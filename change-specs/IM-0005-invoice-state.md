---
status: implemented
updated: 2027-01-01
---

# IM-0005: Invoice state

- **Type:** Feature
- **Previous step:** [IM-0004](IM-0004-application-configuration.md)
- **Next step:** [IM-0006](IM-0006-pdf-archive.md)
- **Target:** [invoice2mail specification](../SPEC.md)

## Summary

Store one record per archived invoice and expose its current delivery state through SQLite.

## Motivation

An invoice can be archived successfully while delivery remains pending. A single date or a filesystem check cannot describe both outcomes.

## Scope

Introduce the new SQLx schema, local queries, consistency checks, and writer lock. Preserve the legacy application path until IM-0007. No automatic migration of Papermill delivery records.

## Behaviour

Use the `invoices` table in section 4 of SPEC.md. Keep invoice numbers as text. Uniqueness covers account, provider, and external ID. Preserve relative path, checksum, recipient, attempt count, timestamps, and last safe error.

Capture `disabled` or `pending` at archive time. Never enable old private invoices retroactively. Provide queries for per-account totals, detailed status and outstanding deliveries, including accounts removed from configuration.

## Technical approach

Use a separate migration set. Detect `uploaded_invoices` before applying any migration. Block initialization beside a populated archive when the database is missing. A preview may assume empty history with a warning. Readers never create or migrate a database.

Hold one exclusive OS-managed writer lock per database across both phases. On writer startup convert abandoned `sending` records to `uncertain`. Use guarded updates in short transactions. Never hold a transaction during network I/O.

## Privacy and security

Keep the database on local storage with user-only access where supported. Store no credentials, attachment bytes, or raw service errors.

## Acceptance criteria

- Repeated inserts for one identity and conflicting paths fail. Identical numbers on different accounts are valid.
- A second writer fails cleanly. Once the first process exits the lock is available again.
- Readers can inspect existing data without the keyring. Read-only operations leave schema and delivery state unchanged.
- A Papermill database remains unchanged. Missing database plus populated archive blocks writes.
- Tests cover valid and invalid transitions, abandoned attempts, status totals, and filtered outbox queries.

## Doc updates

Update `ARCHITECTURE.md` with the schema, migration boundary, and lock lifetime.

## Implementation notes

The new store and its migration set remain separate from the active executable until IM-0007. Tests use temporary databases and a second process to exercise lock contention and release on exit. Native Windows and Linux lock behaviour remains unverified. Archive publication and verification belong to IM-0006. Command execution and network delivery follow in later steps.
