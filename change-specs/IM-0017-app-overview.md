---
status: implemented
updated: 2027-01-02
---

# IM-0017: Overview and invoices

- **Type:** Feature
- **Previous step:** [IM-0016](IM-0016-app-foundation.md)
- **Next step:** [IM-0018](IM-0018-app-setup.md)

## Summary

The app shows at a glance whether everything works, which invoices were downloaded, where they are and what was sent to whom.

## Motivation

Today this information is spread over several commands, a configuration file, a schedule file and a log. Users should see the whole state without asking for it.

## Scope

The areas Overview and Invoices with their actions. Changing settings follows in IM-0018, the schedule and the history in [IM-0019](IM-0019-app-schedule.md).

## Behaviour

The sketches are in [docs/app-design.md](../docs/app-design.md#overview).

### Overview

One sentence at the top says whether everything is fine or what needs attention, with the matching button. Below it:

- **Automatic run:** on or off, last successful run, next run
- **Accounts:** provider, login, start date, latest invoice, whether its invoices are mailed
- **Mail:** sender, recipient and the address for problem reports
- **Folder with the invoices,** with a button that shows it in the file manager

Buttons: **Fetch now** and **Preview** (the dry run: shows what would be fetched and sent, changes nothing). Connection tests, the test message and the paths of settings, database and log are on the settings page.

If something needs attention, it stands at the very top with its button:

| Situation | Button |
|---|---|
| SMS code or new password needed | Sign in now |
| Connection broke while sending (orange) | Show invoice |
| Mail server not reachable | Send again |
| Run missed | Fetch now |
| PDF missing | What can I do? |
| Schedule missing or broken | Repair |

### Invoices

- All invoices with date, account and mail status, a search and the filter **All** or **Not sent yet**.
- The selected invoice shows its number, when it was archived, when and to whom it was sent, and the buttons **Open PDF**, **Show in folder** and **Send again**. Sending again asks once and names the recipient.
- An invoice that was not sent yet shows the reason and **Send now**. Mail that the settings no longer permit leads to the question from [IM-0015](IM-0015-discard-deliveries.md).
- A missing PDF is marked, with the advice to restore it from a backup.

Normally there is nothing to confirm or tick off. A sent invoice is simply sent.

### Connection broke while sending

In rare cases the connection breaks after the message was transmitted, but before the mail server answered that it accepted it. Only then is it unclear whether the message went out. The program does not repeat it by itself, so that no invoice arrives twice in the bookkeeping.

- The invoice is marked **orange** in the list: "Connection interrupted".
- The details explain that it is unclear whether the message arrived, and advise looking in the recipient's inbox or the bookkeeping.
- Two additional buttons appear only in this case: **It arrived** turns it into a normal sent invoice, **Send again** sends it once more.
- The overview shows the case in orange as well and leads directly to this invoice.

After restoring an older backup it can also be unknown whether an invoice was sent. The app treats this in the same way, with a matching explanation.

### Status in plain words

| Database | Shown as |
|---|---|
| `disabled` | Only saved |
| `pending` | Not sent yet |
| `sending` | Being sent |
| `uncertain` | Connection interrupted (orange), or after restoring a backup: Unclear whether it was sent |
| `sent` | Sent, with the date |

## Technical approach

- Every screen shows the result of a command in the JSON mode from [IM-0021](IM-0021-app-interface.md): `status`, `status --list`, `outbox`, `runs` and `settings show`. None of them needs a portal or the keyring.
- **Buttons** start `run`, `run --dry-run`, `check`, `test-mail`, `send`, `resolve` and `resend`. Updates appear while the command works, and the action can be cancelled.
- The app translates problems by their stable code and chooses the matching button.
- The app opens only PDFs that the command line program has listed, and the fixed locations above.

## Privacy and security

Invoice data stays on the computer. The interface shows logins and addresses, which already are in the configuration. Secrets are never shown.

## Decisions

- **Preview, connection test and test message stay available after setup**, because they are the quickest way to find a problem.
- **A confirmation only where it is needed.** Nobody should check every message, but the rare unclear case must stand out, because a duplicate causes work in the bookkeeping.

## Acceptance criteria

- The overview answers without a further click: does it run, when did it last succeed, when does it run next, which address receives the mail, where are the files.
- Every warning offers a next step.
- **It arrived** appears only for an unclear delivery. After either button the next automatic run no longer fails because of it.
- All screens work offline and with a locked keyring, as long as no action needs them.
- A preview and a connection test send no mail and change no invoice.
- Empty lists explain what will appear there.

## Doc updates

`SPEC.md` (app screens), `ARCHITECTURE.md`, `CHANGELOG.md`.
