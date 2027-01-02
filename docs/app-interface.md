# JSON mode for the desktop app

`invoice2mail --json COMMAND` lets another program run a command and read its progress and result. It works with every command. Without `--json` nothing changes. The mode is being built in steps, see [IM-0021](../change-specs/IM-0021-app-interface.md).

[app-interface-examples.jsonl](app-interface-examples.jsonl) contains an example of every message. The tests compare the program with it, and the tests of the app should use it too.

## Rules

- One process per command. Standard output carries one JSON object per line: `start`, any number of `update` and `question` and one `result`. Standard input carries the answers, also one JSON object per line. Diagnostics go to standard error and are not part of the interface.
- Keep standard input open until the `result` arrives. If it ends earlier, the app counts as gone: the program finishes the current invoice and stops, and an open question counts as cancelled.
- If the process ends without a `result`, it was stopped or crashed. Query `status` and `outbox` afterwards.
- `--help` and `--version` print text as usual.
- New message kinds, fields, codes and values can be added at any time. Ignore what you do not know. Only an incompatible change raises `interface`.
- Dates are `YYYY-MM-DD`, times are UTC in RFC 3339. Missing values are `null`.

## Messages

| `type` | Fields |
|---|---|
| `start` | `program`: version of the program, `interface`: version of these messages |
| `update` | `kind` and `data`, see below |
| `question` | `question`: its number, `kind`, and the fields below |
| `result` | `success`, and either `data` or `error` with `code` and `message` |

`success` means the same as exit code 0. It is `false` with `data` if the command worked but something needs attention, for example a pending delivery. `error` means that the command could not run or had to stop.

The exit code is 2 for `usage` and `configuration` and 1 for every other error.

### Codes

Errors, the update `problem` and the outcomes `blocked` and `would_block` carry a `code` for the app and an English text for diagnosis. Show the text for codes you do not know. Saved runs contain the same codes, except those from before this interface.

| Code | Meaning |
|---|---|
| `usage` | wrong arguments |
| `configuration` | the configuration is missing or invalid |
| `password_missing` | no saved portal password |
| `password_rejected` | the portal rejected the password |
| `session_rejected` | the portal ended the session twice |
| `verification_required` | the portal wants an SMS code |
| `portal_failed` | other failure at the portal, such as no connection |
| `document_missing` | the portal lists an invoice without a usable PDF |
| `document_conflict` | the portal lists different documents under one invoice number |
| `download_failed` | the PDF could not be downloaded or compared |
| `settings_invalid` | settings break a rule of the configuration |
| `settings_changed` | the configuration was changed since it was shown |
| `pdf_missing` | a PDF is missing in the archive or was changed |
| `archive_conflict` | another file is in the place of this PDF |
| `archive_failed` | the PDF is invalid or cannot be stored |
| `keyring_unavailable` | the keyring is locked or did not answer |
| `account_removed` | mail waits for an account that is no longer configured |
| `mail_disabled` | mail waits, but is switched off for the account |
| `recipient_changed` | mail waits for an earlier recipient |
| `mail_password_missing` | no saved mail password |
| `mail_password_rejected` | the mail server rejected the password |
| `mail_server_failed` | other failure at the mail server, such as no connection |
| `message_too_large` | the PDF exceeds the size limit |
| `confirmation_required` | the command needs a confirmation |
| `cancelled` | the user cancelled a question |
| `busy` | another run is active |
| `history_missing` | there is no database yet |
| `not_a_trial` | `reset --trial` was used with real data |
| `failed` | anything else |

### Updates

`run`, `download`, `send` and `resend` report progress.

| `kind` | Meaning |
|---|---|
| `empty_history` | a preview found no database and assumes that nothing was downloaded yet |
| `problem` | something failed for an account |
| `would_archive` | preview: this invoice would be downloaded, or compared with an existing PDF |
| `recovered` | an existing PDF matched. Its delivery needs a decision |
| `account` | the downloads of an account are finished, with counts |
| `delivery` | the outcome for one invoice: `sent`, `blocked`, `rejected`, `uncertain`, `discarded`, and in a preview `would_send` or `would_block` |
| `kept` | the user kept blocked mail, which ends the command. `remedy` permits it again |
| `notification_failed` | the failure notification could not be sent |

### Questions and input

| `kind` | Fields | Answer |
|---|---|---|
| `portal_password` | `account`, `rejected`: whether the previous password was wrong | text |
| `sms_code` | `account`. The SMS has been requested | text |
| `mail_password` | `rejected` | text |
| `settings` | | an object, see *Unsaved settings* |
| `confirmation` | `topic`, `data`, and `text` in English | `true` or `false` |

Topics are `resend` (send an invoice again), `discard` (discard mail that the settings no longer permit, `code` names the cause), `forget` (`account` is `null` for the mail password), `reset` and `discard_trial` (`invoices` is their number). Without an answer of `true` nothing is changed.

The program waits for the answer. There is never more than one open question.

| Input | Meaning |
|---|---|
| `{"type":"answer","question":1,"answer":"…"}` | answers question 1. `null` means that the user cancelled it |
| `{"type":"cancel"}` | finish the current invoice and stop, like Ctrl+C. An open question counts as cancelled. Later input is ignored |

Passwords and codes appear in no message, log or error. Input that is not understood is ignored.

### Results

| Command | `data` |
|---|---|
| `run`, `download`, `send` | `accounts`, `problems` and `deliveries` as in the updates, `pending` and `uncertain` after the run, `interrupted` |
| `status` | `accounts` with `since` (`null` if no longer configured) and `totals` (`null` without invoices), and `last_run` |
| `status --list`, `outbox` | `invoices`. `path` is relative to the archive |
| `runs` | `runs`, newest first, each with `result` as above or `null` if the run never finished, and `last_complete`: the last `run` over all accounts without problems. `code` is `null` in old entries |
| `check account NAME` | `since`, `invoices` with date and number, `problems` of the listing |
| `check mail` | empty |
| `forget account NAME`, `forget mail` | empty. `success` is `false` if the user declined, also below |
| `reset` | `backup`: new path of the old database, `null` if declined |
| `reset --trial` | `trial`: `deleted` PDFs and `kept` ones whose content was changed, `null` if declined |
| `update-database` | empty |
| `settings show`, `settings save` | see *Changing the settings* |
| `check folder PATH` | `path` resolved, `exists`, `empty`. A new archive needs an empty folder |
| `resolve` | `id` and the new `status` |
| `resend` | `id` and `delivery`, `null` if nothing was sent |
| `test-mail` | `outcome` (`accepted`, `rejected`, `unknown`) and `recipient` |

### Unsaved settings

`check account NAME --draft` and `check mail --draft` need no configuration. They ask a question of the kind `settings` instead:

- Account: `provider`, `username`, `since`
- Mail: the keys of the `[mail]` section

A check that works has the same effect on the keyring as a run: a password that the user entered is saved once it was accepted.

### Changing the settings

`settings show` returns:

- `settings`: the values with the keys of the configuration file, `null` if there is no file yet
- `revision`: changes whenever the file changes, `null` if there is no file
- `paths`: resolved `config`, `archive` (`null` if unknown) and `state`
- `program`: version

`settings save` asks a question of the kind `settings`. Answer with `{"revision": …, "settings": {…}}`: the revision from `settings show` and the **complete** new settings. Accounts are matched by `name`. A missing or `null` value is removed, and an account or `mail` section that is missing is deleted. Only values that differ are written, so comments stay.

If the change would block mail that is still waiting, the program asks for a `confirmation` with the topic `discard` first. Without `true`, nothing is written, and the result has `success: false` and a `revision` of `null`. Otherwise `revision` is the new one.

### Trial and reset

`trial = true` in the configuration marks a trial. `reset --trial` deletes its database and the PDFs recorded there, and refuses an unmarked configuration or the default database. Other files, the folder of the archive, the configuration and the lock file `NAME.lock` stay.

`reset` keeps the PDFs, so that the next run needs another, empty archive folder.

## Not available yet

- **Codes in `last_error`.** The invoices of `outbox` and `status --list` carry only the text of the last failure.
