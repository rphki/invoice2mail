---
status: implemented
updated: 2027-01-01
---

# IM-0015: Discard queued mail of a removed account

- **Type:** Feature
- **Previous step:** [IM-0014](IM-0014-run-history.md)
- **Next step:** [IM-0016](IM-0016-app-foundation.md)

## Summary

If mail is still queued for an account that was removed, the program warns and asks: cancel, or discard the mail.

## Motivation

Queued mail of a removed account is blocked, which is intended. But it cannot be discarded either. Every scheduled run then fails and sends a notification until the account is restored.

## Scope

All queued mail that the configuration no longer permits:

- the account was removed,
- `send_mail` was switched off for it,
- the configured recipient changed.

Pending and uncertain deliveries are both covered. Not included: discarding mail of an account that may still send, deleting PDFs or invoice records, and editing the configuration.

## Behaviour

Accounts are removed by editing `config.toml`. The program notices that only at the next command, so it cannot warn before the edit. The question therefore comes at the start of the next interactive `run` or `send`, before any portal or mail server is contacted:

```text
Account "o2-work" was removed, but 3 invoices are still waiting to be sent.
Discard these mails? The PDFs stay in the archive. (y/N)
```

- **No, the default:** nothing changes and the command stops with exit code 1. The output explains which setting to restore, for example the `[[accounts]]` entry with the same name.
- **Yes:** the mails are discarded and the command continues. The invoices stay in the archive and appear as `disabled` in `status --list`. They are not sent later, even if the account returns.
- **Several accounts** are asked about one after the other. Discarded mail stays discarded if a later question is declined.
- **Uncertain deliveries** are counted separately in the question, because they may already have arrived.

An unattended run never decides. It continues with the other accounts, fails and notifies as before. The notification tells the user to run `invoice2mail send` in a terminal to decide. A preview only reports the blocked mail.

`--account` accepts only configured names, so a removed account is asked about in a command without this filter.

## Technical approach

- `delivery.rs` already decides in `authorize` whether the configuration permits a delivery. Group the blocked rows in scope by account and reason, and ask through `Prompt::confirm` from [IM-0012](IM-0012-prompt-interface.md).
- Add a guarded transition from `pending` or `uncertain` to `disabled`, which clears the recipient and the last error. Attempts and timestamps stay. The existing schema allows this, so no migration is needed.
- Record a declined question as an `interrupted` run.
- Report each discarded delivery as an update, so that it appears in the output and in the run history.

The planned desktop app can ask the same question before it removes an account. There, cancelling really means that the account stays.

## Privacy and security

Nothing new is sent or logged. The question names the account and the number of invoices. If the recipient changed, it also names the previous one, which `outbox` shows as well.

## Decisions

- **Reuse `disabled` instead of adding a state.** It already means archived and never sent. The trade-off: the list does not distinguish discarded mail from invoices that were local from the start. The run history does.
- **Ask, do not add a command.** The question appears exactly when a decision is needed.
- **The default is no**, because discarding cannot be undone with the program.

## Acceptance criteria

- Declining changes no record and contacts neither a portal nor a mail server.
- Accepting affects only the deliveries named in the question. The PDFs stay, and the following run does not fail because of them.
- Restoring the account never sends discarded mail, and the invoices are not downloaded again.
- Unattended runs and previews ask nothing and discard nothing.
- Tests cover all three causes, pending and uncertain deliveries, and several accounts.

## Doc updates

`SPEC.md` sections 4 and 6, `README.md`, `ARCHITECTURE.md` and `CHANGELOG.md`.
