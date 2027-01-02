# JSON mode for the desktop app

`invoice2mail --json COMMAND` lets another program run a command and read its progress and result. It works with every command. Without `--json` nothing changes. The mode is being built in steps, see [IM-0021](../change-specs/IM-0021-app-interface.md).

[app-interface-examples.jsonl](app-interface-examples.jsonl) contains an example of every message. The tests compare the program with it, and the tests of the app should use it too.

## Rules

- One process per command. Standard output carries one JSON object per line: `start`, any number of `update` and one `result`. Diagnostics go to standard error and are not part of the interface.
- If the process ends without a `result`, it was stopped or crashed. Query `status` and `outbox` afterwards.
- `--help` and `--version` print text as usual.
- New message kinds, fields, codes and values can be added at any time. Ignore what you do not know. Only an incompatible change raises `interface`.
- Dates are `YYYY-MM-DD`, times are UTC in RFC 3339. Missing values are `null`.

## Messages

| `type` | Fields |
|---|---|
| `start` | `program`: version of the program, `interface`: version of these messages |
| `update` | `kind` and `data`, see below |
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
| `busy` | another run is active |
| `history_missing` | there is no database yet |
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

### Results

| Command | `data` |
|---|---|
| `run`, `download`, `send` | `accounts`, `problems` and `deliveries` as in the updates, `pending` and `uncertain` after the run, `interrupted` |
| `status` | `accounts` with `since` (`null` if no longer configured) and `totals` (`null` without invoices), and `last_run` |
| `status --list`, `outbox` | `invoices`. `path` is relative to the archive |
| `resolve` | `id` and the new `status` |
| `resend` | `id` and `delivery`, `null` if nothing was sent |
| `test-mail` | `outcome` (`accepted`, `rejected`, `unknown`) and `recipient` |

## Not available yet

- **Questions.** The program cannot ask for a password, an SMS code or a confirmation in this mode. It reports missing credentials as a problem, never requests an SMS, and `resend` needs `--yes`. Blocked mail stays queued without a question.
- **Codes in `last_error`.** The invoices of `outbox` and `status --list` carry only the text of the last failure.
