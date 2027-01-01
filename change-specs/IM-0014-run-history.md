---
status: implemented
updated: 2027-01-01
---

# IM-0014: Run history

- **Type:** Feature
- **Previous step:** [IM-0013](IM-0013-structured-results.md)

## Summary

Every `run`, `download` and `send` is saved with its time, its outcome and its errors. `status` shows the latest one.

## Motivation

The database only knew invoices and their last delivery attempt. Whether yesterday's scheduled run happened at all, and what failed at the portal, was visible only in a log file. The planned desktop app needs a history to show.

## Scope

A second table, and one line in `status`. Not included: a command that lists old runs, deletion of old entries, and entries for `resolve`, `resend` and `test-mail`.

## Behaviour

`status` ends with a line such as `Last run: 2026-07-02 09:00, run, unattended, problems`, in local time. The exit code of `status` still depends only on outstanding deliveries.

| Outcome | Meaning |
|---|---|
| `running` | in progress |
| `success` | nothing needs attention |
| `problems` | completed with failures or unresolved deliveries |
| `interrupted` | stopped by the user, or the program ended unexpectedly |
| `failed` | the state could no longer be recorded reliably |

## Technical approach

The table `runs` comes with a new migration. The entry is written before the first external action and completed at the end, including the result of the failure notification. The next writer marks an abandoned `running` entry as `interrupted`, as it does for deliveries.

Counts, problems and deliveries are stored as JSON in one column, built from the results of [IM-0013](IM-0013-structured-results.md). They are only displayed as a whole, so separate tables would add structure without a use.

## Privacy and security

The entry contains account names, counts, invoice IDs from the local database, issue dates and the sanitized reasons. It contains no logins, invoice numbers, secrets or portal responses.

## Decisions

- **Previews leave no entry**, because they must not write.
- **A run that cannot open the database leaves no entry.** This includes a second run while another one is active. The failure notification and the log cover it.
- **Entries are kept.** One run per day adds about a kilobyte.
- **Line endings:** `.gitattributes` fixes them for SQL files. SQLx compares checksums of the migrations, and a Windows checkout would otherwise produce a program that rejects databases from other builds.

## Acceptance criteria

- Successful, failed, interrupted and partially failed runs are distinguishable, and the stored problems match the returned result.
- An abandoned entry is marked by the next writer. Previews and reports do not change the database.
- `status` works with a locked keyring, as before.

## Doc updates

`SPEC.md` section 4, `ARCHITECTURE.md`, `README.md`, `CHANGELOG.md`.
