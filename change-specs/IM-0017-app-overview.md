---
status: proposed
updated: 2027-01-02
---

# IM-0017: Overview, invoices and outbox

- **Type:** Feature
- **Previous step:** [IM-0016](IM-0016-app-foundation.md)
- **Next step:** [IM-0018](IM-0018-app-setup.md)

## Summary

The app shows at a glance whether everything works, which invoices were downloaded, where they are and what was sent to whom.

## Motivation

Today this information is spread over several commands, a configuration file, a schedule file and a log. Users should see the whole state without asking for it.

## Scope

The screens Overview, Invoices and Outbox with their actions. Changing settings follows in IM-0018, the schedule and the list of runs in [IM-0019](IM-0019-app-schedule.md).

## Behaviour

### Overview

One sentence at the top says whether everything is fine or what needs attention, with the matching button. Below it:

- **Automatic run:** on or off, last successful run, next run
- **Accounts:** provider, login, start date, latest invoice, whether its invoices are mailed
- **Mail:** sender, recipient and the address for problem reports
- **Folders and files:** invoices, settings, database and log, each with its full path and a button that shows it in the file manager

Buttons: **Fetch now**, **Preview** (the dry run: shows what would be fetched and sent, changes nothing), **Test connection** for each account and the mailbox, **Send test message**.

### Invoices

- All invoices with date, provider, account, number and mail status, with a filter and search.
- Open the PDF, show it in the folder, send it again after a confirmation that names the recipient.
- The details show when it was archived, when and to whom it was sent, and the last error.
- A missing PDF is marked, with the advice to restore it from a backup.

### Outbox

- Waiting and uncertain deliveries with reason and recipient.
- For an uncertain delivery the app explains that it may have arrived and asks the user to check the recipient's inbox first. Then **It arrived** or **Send again**.
- **Send now** for waiting invoices.
- Mail that the settings no longer permit leads to the question from [IM-0015](IM-0015-discard-deliveries.md).

### Status in plain words

| Database | Shown as |
|---|---|
| `disabled` | Only saved |
| `pending` | Waiting to be sent |
| `sending` | Being sent |
| `uncertain` | Unclear whether it arrived |
| `sent` | Sent, with the date. Help explains that the mail server accepted it, which does not prove that it arrived |

## Technical approach

- Every screen shows the result of a command in the JSON mode from [IM-0021](IM-0021-app-interface.md): `status`, `status --list`, `outbox`, `runs` and `settings show`. None of them needs a portal or the keyring.
- **Buttons** start `run`, `run --dry-run`, `check`, `test-mail`, `send`, `resolve` and `resend`. Updates appear while the command works, and the action can be cancelled.
- The app translates problems by their stable code and chooses the matching button.
- The app opens only PDFs that the command line program has listed, and the fixed locations above.

## Privacy and security

Invoice data stays on the computer. The interface shows logins and addresses, which already are in the configuration. Secrets are never shown.

## Decisions

- **Preview, connection test and test message stay available after setup**, because they are the quickest way to find a problem.

## Acceptance criteria

- The overview answers without a further click: does it run, when did it last succeed, when does it run next, which address receives the mail, where are the files.
- Every warning offers a next step.
- All screens work offline and with a locked keyring, as long as no action needs them.
- A preview and a connection test send no mail and change no invoice.
- Empty lists explain what will appear there.

## Doc updates

`SPEC.md` (app screens), `ARCHITECTURE.md`, `CHANGELOG.md`.
