---
status: proposed
updated: 2027-01-01
---

# IM-0007: Invoice download and application switch

- **Type:** Change
- **Previous step:** [IM-0006](IM-0006-pdf-archive.md)
- **Next step:** [IM-0008](IM-0008-smtp-delivery.md)
- **Target:** [invoice2mail specification](../SPEC.md)

## Summary

Switch the executable from Papermill to invoice2mail. Users can download and archive invoices, inspect status, and review queued deliveries.

## Motivation

IM-0002 through IM-0006 establish the provider, credential, configuration, state, and archive behavior needed to replace the old transfer loop in one working change.

## Scope

Enable `download`, `status`, `status --list`, and `outbox` with applicable filters and previews. Until IM-0010, direct users to the available explicit commands when invoked without a command. Never imply that mail has been sent.

Remove setup and source wizards, sinks, bindings, Paperless, `mark`, the old transfer loop and obsolete migrations from the active application. Leave existing user files and Papermill keyring entries untouched. Remove the optional trace tool here.

## Behaviour

Validate configuration first. Process eligible items by date and number. Skip known identities and report missing files without resetting delivery. For each new invoice, fetch, validate, publish, then register `pending` or `disabled`. Continue on individual failures. A database failure that prevents reliable state updates stops further external work.

For a file without a row in an existing database, fetch the provider copy and compare checksums. On a match register `uncertain` with zero attempts for mail-enabled accounts or `disabled` otherwise. If comparison fails, leave the file untouched and report the conflict.

## Technical approach

Rename the Cargo package, default binary, logging target, metadata and release workflow binary together. Keep the version unchanged. Connect the earlier modules and retire transitional callers. Have dry runs list prospective actions without downloading PDFs, migrating data, writing secrets, or connecting to SMTP.

Remove `src/bin/papermill-trace.rs`, its Cargo target and feature, and direct dependencies used only by that feature. Refresh the lockfile and remove the trace-specific audit exception and rationale from `deny.toml`. Check the remaining dependency graph with all features enabled.

## Privacy and security

Keep diagnostics free of personal data. Test the flow with invented provider responses, temporary archives and databases. Real-account verification requires separate authorization.

## Decisions

### Retire the trace tool and preserve its history

The developer utility is not required for normal downloads. [IM-0001](IM-0001-repository-setup.md) records why the audit excluded its dependency chain through `chromiumoxide` and `zip`. Removing the unused tool reduces maintenance and lets us check the whole remaining graph.

If portal behavior changes, first review any maintained fixes in [upstream Papermill](https://github.com/DASPRiD/papermill). Even if upstream development stops or the repository disappears, the fork retains the [original source](https://github.com/rphki/invoice2mail/blob/a6ef8f04df88a0ab6b74adc659991aa3390baf8d/src/bin/papermill-trace.rs) and its [manifest](https://github.com/rphki/invoice2mail/blob/a6ef8f04df88a0ab6b74adc659991aa3390baf8d/Cargo.toml) in the inherited history at commit `a6ef8f04df88a0ab6b74adc659991aa3390baf8d`.

That revision preserves source code only. Future compatibility, dependency availability, and security fixes are unknown. Treat any future reuse as a separate decision requiring a fresh dependency and privacy review. Do not assume the historical build is safe or restore the audit exception.

## Acceptance criteria

- The installed binary, help text, logging and release artifact names agree on `invoice2mail`. The version is unchanged.
- A repeat run downloads no known PDFs. The inclusive date filter admits late eligible invoices.
- A failed invoice or account leaves independent work possible. Conflicting references and missing documents are reported.
- Crash recovery and database restoration never queue an existing file for automatic delivery without a decision.
- No legacy commands, trace target, trace feature or trace-only dependencies remain. Local Rust checks, dependency audit and workflow lint cover the switch.
- No SMTP connection occurs during download. Status and outbox work with a locked keyring.

## Doc updates

Update `README.md`, `ARCHITECTURE.md`, `AGENTS.md`, `WORKFLOW.md`, `STATUS.md` and `CHANGELOG.md`. Correct inherited package and trace references where they describe the current product. Keep historical decisions intact.
