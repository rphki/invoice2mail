# invoice2mail

**Get your invoices delivered by email, even when your provider doesn't support it.**

Design specification · 1 January 2027 · Implemented, partly verified with real accounts

Some providers require customers to sign in every month to download a PDF. With invoice2mail, a scheduled command checks those portals, saves each new invoice in a permanent local archive, and emails a copy to an address you choose. That address can belong to you, your accountant, or a document processing service.

This document describes the CLI as designed and implemented. [IM-0011](change-specs/IM-0011-finalize-invoice2mail.md) records the evidence for each acceptance scenario and what is still unverified.

## 1. Scope and origins

invoice2mail is a fork of [Papermill by DASPRiD](https://github.com/DASPRiD/papermill), based on version 0.2.0. Papermill provides the portal clients and supports routing documents to multiple destinations. This fork focuses on one common workflow: archive every invoice and optionally forward it by email.

A desktop app for people who never open a terminal starts the same command line program and shows its results. The command line program remains available on its own.

The first release targets Vodafone Germany and O2 Germany. Keep the provider code under `src/sources/vodafone/` and `src/sources/o2/` to make upstream fixes easier to incorporate. Each provider handles authentication, lists invoices, and downloads a selected document. New providers implement the same interface. They need no knowledge of SMTP, SQLite, the keyring, or archive layout.

The inherited interface needs two changes. Pass credentials into the provider and return new device credentials to the caller, which decides whether to store them. Replace the single `InvalidCredentials` error with distinct errors for a rejected password, an expired or rejected session, and required verification. After an expired session, sign in again once with the same credentials. If that fails too, stop processing the account for this run.

| Component | Responsibility |
|---|---|
| `config.toml` | Define accounts, start dates, archive location, and delivery settings |
| Year directories | Keep the original PDF bytes permanently at a stable path |
| `state.db` | Record invoice identity, archive integrity, and delivery status |
| Outbox | Query outstanding deliveries in SQLite without moving files |

The fork replaces Papermill's setup wizards, named sinks, bindings, Paperless integration, and `mark` command. Scheduling belongs to the operating system. The initial scope includes one archive, one SMTP configuration, and one recipient shared by all mail-enabled accounts.

### Design philosophy

invoice2mail is for individuals and small businesses who want to collect invoices on their own computers. The first run should be as simple as writing one TOML file and running one command in a terminal. Subsequent runs should work in the same user's signed-in desktop session.

- Keep one configuration file, one local archive, one SQLite database, and one OS keyring.
- Send eligible invoices to one email address. A per-account switch keeps personal invoices local.
- Let the operating system schedule the same CLI that the user runs manually. No background service, browser, or external database is required.
- Keep provider-specific behavior inside the provider. Add new deployment options only when there is a concrete use case and a way to test them.

See the [Papermill design review](PAPERMILL-REVIEW.md) for the upstream behavior, trade-offs, and failure cases behind these decisions.

### Platform support

Ship one native executable per primary target. Users need a desktop account with an accessible, unlocked system keyring. Run scheduled jobs as that same user in the signed-in session. A language toolchain is unnecessary. Headless servers and NAS deployments are outside the first release's support scope. Docker packaging is deferred.

| OS | Primary release targets | Optional future targets | Example scheduler |
|---|---|---|---|
| Linux | x86-64 and ARM64 (musl) | — | systemd user timer |
| macOS | Apple silicon (ARM64) | Intel x86-64 | launchd LaunchAgent |
| Windows | x86-64 | ARM64 | Task Scheduler while logged on |

Run automated tests on Linux, macOS, and Windows in CI. Build a release artifact for each primary target and smoke-test its CLI on a compatible runner. Exercise path handling, file locking, and archive publication on all three operating systems.

Use macOS Keychain, Windows Credential Manager, or an available Secret Service implementation on Linux. Test scheduled access in the intended user session. Desktop login alone does not guarantee that the keyring is unlocked or accessible to a scheduled task.

## 2. Configuration

Use the platform defaults below unless `--config PATH` selects another configuration file or `state` overrides the database path. Use the operating system's directory APIs to resolve user directories.

| OS | Configuration | SQLite database |
|---|---|---|
| Linux | `~/.config/invoice2mail/config.toml` | `~/.local/share/invoice2mail/state.db` |
| macOS | `~/Library/Application Support/invoice2mail/config.toml` | `~/Library/Application Support/invoice2mail/state.db` |
| Windows | `%APPDATA%\invoice2mail\config.toml` | `%LOCALAPPDATA%\invoice2mail\state.db` |

On Linux, honor `XDG_CONFIG_HOME` and `XDG_DATA_HOME` when set. The program never rewrites the configuration file. The following example uses fictional addresses.

```toml
since = "2026-01-01"

[archive]
directory = "~/Invoices"

[mail]
host = "smtp.example.com"
port = 587
encryption = "starttls"
username = "sender@example.com"
from = "sender@example.com"
to = "receipts@example.org"
notify = "me@example.com"

[[accounts]]
name = "vodafone-work"
provider = "vodafone"
username = "work@example.com"
send_mail = true

[[accounts]]
name = "o2-work"
provider = "o2"
username = "o2-work@example.com"
since = "2026-07-01"
send_mail = true

[[accounts]]
name = "o2-personal"
provider = "o2"
username = "personal@example.com"
send_mail = false
```

Top-level keys such as `since` and `state` must appear before the first table header.

### Validation and defaults

- Require `archive.directory`. Expand a leading `~/` to the user's home directory on all platforms. Resolve relative paths against the configuration file's directory. Accept native absolute paths, including Windows drive paths such as `'D:\Accounting\Invoices'` in TOML. Keep the archive and SQLite database on local storage. Avoid folders synchronized by a cloud service. On macOS, protected folders such as `~/Documents` can be inaccessible to scheduled programs.
- Accept an optional top-level `state` key with the path of the SQLite database, for example `state = "~/Invoices-state/state.db"`. Apply the same path rules as for `archive.directory`.
- Require at least one account. Each `name` is a unique, stable identifier containing lowercase ASCII letters, digits, and interior hyphens. Keep it when changing a login for the same account. Use a new ID for a different customer. Renaming an account can cause duplicate downloads and emails.
- Require `provider` (`o2` or `vodafone`), `username`, and an explicit boolean `send_mail` per account. Require the SMTP username in `mail` when configured.
- Require the complete `mail` block if any account enables delivery or the user runs `test-mail`. Accept one sender and one recipient. The optional `notify` address receives failure notifications and defaults to `from`. The three addresses can be chosen freely and may be equal. Require a successful TLS upgrade for `starttls` (typically port 587) or TLS from connection start for `tls` (typically port 465). Verify server certificates and never fall back to plaintext.
- Reject unknown fields, duplicate keys, duplicate account IDs, invalid addresses, and missing or invalid effective dates before contacting a provider.

### Credentials and first use

The OS keyring is the only persistent secret store. The configuration file contains usernames and connection settings. There is no password field, environment variable fallback, separate secrets file, setup wizard, or credentials subcommand. Never put passwords, SMS codes, or device credentials in SQLite, logs, or diagnostic files.

1. Open the keyring only when an operation needs a secret. `status` and `outbox` work without it. `download` needs only portal credentials. `send` needs only SMTP credentials and only when an invoice or a failure notification is ready to send.
2. Use the `invoice2mail` service namespace. Scope portal credentials to provider, stable account name, and login. Scope SMTP credentials to host, port, and username. Keep the O2 device credential separate from the password and isolated per account and login.
3. On a missing entry, prompt once in an interactive terminal with input hidden. Save a new password only after successful authentication to the relevant service. A locked or unavailable keyring is an access error, not a missing entry. In an interactive terminal, the operating system may ask the user to unlock it. Without a terminal, give up on keyring access after 30 seconds, report the problem, and explain how to unlock it. Enforce this limit in invoice2mail because the Linux keyring library otherwise waits for its unlock dialog for up to a year by default.
4. On explicit password rejection, offer one interactive replacement attempt. Keep the previous entry until its replacement succeeds. Session expiry, SMS challenges, network failures, and general authorization errors must never delete saved passwords. Submit a password at most once per login attempt. If the portal asks for it again, treat that as a rejection.
5. Load any saved O2 device credential before login. On first use, complete any SMS verification interactively. After successful login, persist a device credential whenever O2 issues or refreshes one. Make sure a refreshed credential replaces the loaded one even if the portal sets its cookie with a different domain or path. If the write fails, report the affected account and do not claim setup succeeded. Device recognition can reduce future prompts but O2 can still request verification.
6. Without a terminal, never wait for input and never request an SMS code. Check for a terminal before asking O2 to send one. If a secret is missing or verification is required, identify the affected account and ask the user to run the command interactively. Continue independent work and return a failure status. An SMTP authentication problem leaves deliveries queued.

A dry run may read the keyring and prompt for temporary input but never saves or replaces secrets, including O2 device credentials. Use a regular interactive run for initial setup.

### Start date and duplicate detection

`since` is a **fixed, inclusive lower bound** on the invoice issue date, expressed as `YYYY-MM-DD`. Each account must supply it directly or inherit the global value. An account value overrides the global one. No run advances this date.

Suppose you handled all O2 invoices through June manually. With `since: "2026-07-01"`, June stays out of scope even if the archive is empty. A July 1 invoice qualifies even if it first appears after an August invoice has been archived.

On every run, list the available invoices and filter by issue date. The current providers can apply this filter locally. For eligible invoices, use the SQLite identity to decide which PDFs to fetch. Moving `since` earlier may trigger additional downloads **and emails**. Moving it later never deletes records or cancels pending mail.

## 3. Command line

```text
invoice2mail [--config PATH] [--account NAME] [--dry-run] [--json | --unattended] [--log-file PATH] [COMMAND]
```

| Command | Behavior |
|---|---|
| `invoice2mail` or `invoice2mail run` | Download and archive first, then process the outbox, including earlier pending items |
| `invoice2mail download` | Archive new invoices and queue eligible deliveries without contacting SMTP |
| `invoice2mail send` | Process pending deliveries from the archive without contacting providers |
| `invoice2mail status` | Show each account's start date, latest invoice date, and counts by archive and delivery status, then the latest run |
| `invoice2mail status --list` | List all invoices with local ID, account, path, and delivery status |
| `invoice2mail outbox` | Show pending and uncertain deliveries with ID, account, date, number, recipient, status, attempts, and last error |
| `invoice2mail resolve 42 --sent` | Mark an uncertain delivery complete after checking receipt manually |
| `invoice2mail resolve 42 --retry` | Release an uncertain delivery for the next send |
| `invoice2mail resend 42` | Explicitly send a previously sent invoice again to the original recipient |
| `invoice2mail check account NAME` | Sign in and list the available invoices. Save a newly entered password once it is verified. Download nothing |
| `invoice2mail check mail` | Sign in to the mail server. Send nothing |
| `invoice2mail check folder PATH` | Store, compare and remove a test PDF in a temporary subfolder |
| `invoice2mail forget account NAME`, `invoice2mail forget mail` | Remove the saved password, and the O2 device credential, after confirmation |
| `invoice2mail reset` | Move the database aside as a backup after confirmation. Keep the PDFs |
| `invoice2mail reset --trial` | Delete the database and its recorded, unchanged PDFs after confirmation. Requires `trial = true` and a database other than the default one |
| `invoice2mail update-database` | Apply pending migrations under the writer lock |
| `invoice2mail settings show` | Show the version and the paths of the configuration, archive and database. With `--json` also the values |
| `invoice2mail --json settings save` | Check changed settings from the app and write them. Keep comments, refuse if the file changed in the meantime, and ask first if waiting mail would be blocked. No other command writes the configuration |
| `invoice2mail runs` | Show recent runs and the last unfiltered `run` without problems |
| `invoice2mail test-mail` | Send a clearly labeled test message without an invoice to the configured recipient |

- `--account` restricts both phases of `run` and applies to `download`, `send`, `status`, and `outbox`. Reject unknown names. Single-invoice commands take the SQLite ID shown by `outbox` or `status --list`.
- `--dry-run` applies to `run`, `download`, and `send`. Previewing downloads requires portal login and listing. Do not fetch PDF contents, connect to SMTP, write files or keyring entries, or migrate SQLite. If the database is missing, clearly label the preview as assuming an empty history.
- `resend` requires confirmation showing the invoice number and recipient, or `--yes`. Apply the usual delivery checks. `resolve` never sends mail. A successful `test-mail` only verifies SMTP acceptance.
- Print per-account results and a final summary. Send diagnostics to stderr. Exit with `0` on success, `1` on operational failures or unresolved deliveries in scope, and `2` on invalid arguments or configuration. Intentionally queued mail after `download` is expected.

- `--json` applies to every command and is meant for the desktop app. It writes progress and the result as [JSON messages](docs/app-interface.md) and keeps the exit codes. Somebody is present and answers questions through the app, so a failed run sends no notification.

For a first run, open a terminal in your desktop session. The first download prompts for missing portal passwords and any required SMS code. Inspect the queue before sending. The first delivery prompts for the SMTP password.

```sh
invoice2mail download
invoice2mail outbox
invoice2mail send
invoice2mail status --list
```

## 4. SQLite schema

Use one table for invoices and one for the run history. SQLx may track migrations separately. Store timestamps in UTC using a consistent RFC 3339 representation. Keep issue dates as calendar dates and invoice numbers as text to preserve leading zeros.

```sql
CREATE TABLE invoices (
    id              INTEGER PRIMARY KEY,
    account         TEXT NOT NULL,
    provider        TEXT NOT NULL CHECK (provider IN ('o2', 'vodafone')),
    external_id     TEXT NOT NULL,
    number          TEXT NOT NULL,
    issued_on       TEXT NOT NULL,
    relative_path   TEXT NOT NULL UNIQUE,
    sha256          TEXT NOT NULL CHECK (length(sha256) = 64),
    archived_at     TEXT NOT NULL,
    recipient       TEXT,
    mail_status     TEXT NOT NULL CHECK (mail_status IN
                        ('disabled', 'pending', 'sending', 'uncertain', 'sent')),
    attempts        INTEGER NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    last_attempt_at TEXT,
    sent_at         TEXT,
    last_error      TEXT,
    UNIQUE (account, provider, external_id),
    CHECK ((mail_status = 'disabled') = (recipient IS NULL)),
    CHECK (mail_status <> 'sent' OR sent_at IS NOT NULL)
);

CREATE INDEX invoices_outbox ON invoices (mail_status, issued_on, id);

SELECT id, account, number, relative_path, recipient
FROM invoices
WHERE mail_status = 'pending'
ORDER BY issued_on, id;
```

The second table records each `run`, `download` and `send`: command, account filter, whether the run was unattended, start, end, outcome and the per-account counts with sanitized errors. Write the entry before the first external action and complete it at the end. The next writer marks an abandoned entry as interrupted. Previews leave no entry. See [IM-0014](change-specs/IM-0014-run-history.md).

**Invoice identity.** Both current providers use the invoice number as the external ID. Collapse identical references in a listing. O2 lists one bill under every contract it covers. Archive and send such a bill once. If the same number points to conflicting documents, report the conflict before overwriting any lookup entry and skip that invoice. A provider that issues distinct invoices with identical numbers must supply a stable disambiguating key.

**Delivery policy.** Capture the recipient and delivery decision when archiving. An invoice marked `disabled` stays local even if delivery is enabled later. If an account disappears, delivery is disabled, or the configured recipient changes, keep outstanding entries visible and block delivery with an explanation. Never silently redirect queued invoices. At the start of an interactive `run` or `send`, before contacting a portal or mail server, ask whether to discard the blocked pending and uncertain entries. The default is no, which changes nothing and ends the command with exit code `1`. Discarding sets `disabled` and clears the recipient and last error. Discarded mail is never sent, even if the setting returns. See [IM-0015](change-specs/IM-0015-discard-deliveries.md).

**Concurrency.** Only one writer may use a database at a time. Hold an exclusive OS-managed lock across both phases. A competing writer must exit with an error. Keep SQLite transactions short and outside network operations. Each archive belongs to exactly one database.

## 5. Download and archive

1. Validate configuration, acquire the writer lock, open SQLite, and check the schema. Recover interrupted deliveries as described in section 6.
2. Sign in per account and process eligible invoices in ascending order of issue date and number. O2 initially supports active mobile subscriptions. If an SMS challenge requires a terminal and none is available, report an account error. Vodafone returns Base64-encoded content. O2 returns PDF bytes directly. Report eligible entries without a usable document instead of skipping them silently.
3. Skip known invoice identities. Report missing archive files without resetting delivery status. Losing a local copy must never trigger another email.
4. Build the relative path `{year}/{date}_{account}_{number}.pdf` using the issue date, for example `2026/2026-07-01_o2-work_001234.pdf`. Replace path separators and unsafe characters in the invoice number. Keep all writes inside the archive root and reject path collisions.
5. Fetch the complete PDF. Reject HTTP errors, empty responses, missing PDF headers, and files without a `%%EOF` marker in the last 1,024 bytes. These checks detect obvious errors but cannot guarantee readability or rule out password protection. Compute SHA-256 over the original bytes.
6. Create a unique temporary file exclusively in the target year directory. Write all bytes, flush and sync the file, then publish it atomically on the same filesystem without replacing an existing file. Sync directory changes where supported. Clean up temporary files owned by the failed operation.
7. Once the archive file is durable, insert the invoice in a SQLite transaction. Set `pending` and the recipient for mail-enabled accounts, or `disabled` and a null recipient for archive-only accounts. The new row also prevents future duplicate downloads.
8. Continue after an individual invoice failure. If login or listing fails, continue with the next account. Previously queued mail remains eligible even after a portal failure. If SQLite cannot reliably persist state, stop before taking further external actions.

**Recovery after publication but before commit.** If the target file exists without a matching row, fetch the original from the provider and compare checksums. If they match, keep the existing file and insert the missing row. For a mail-enabled account, use `uncertain` with zero attempts instead of `pending`. The same situation arises after restoring an older database backup, when the invoice may already have been sent, so the user must decide. For an archive-only account, use `disabled`. Otherwise, including when comparison is impossible, report the conflict and neither overwrite nor send the file. A filename alone never authorizes an attachment.

## 6. Email delivery

Send one plain MIME message per invoice using authenticated SMTP over TLS, for example with Rust's `lettre` library. Attach the original PDF as `application/pdf` and leave it in the archive.

| Field | Example |
|---|---|
| To | `receipts@example.org` |
| Subject | Vodafone invoice 001234 dated 2026-07-01 |
| Attachment | `2026-07-01_vodafone-work_001234.pdf` |

1. Settle mail that the configuration no longer permits, as described in section 4. Unattended runs and previews neither ask nor discard.
2. Select eligible `pending` IDs once at the beginning of the send phase. Attempt each at most once per run.
3. Check account authorization and recipient. Read the archive file and compare its checksum with SQLite. Attach only the verified bytes. Record a clear error and block delivery if the file is missing or changed.
4. Check the encoded MIME message against a limit of 20,000,000 bytes, or the smaller `SIZE` the server advertises. Local validation and configuration failures leave the invoice pending without incrementing `attempts`.
5. Immediately before SMTP submission, conditionally update `pending` to `sending`, increment `attempts`, and set `last_attempt_at` in one transaction. Proceed only after a successful commit affecting exactly one row.
6. If connecting, negotiating TLS or signing in fails, nothing is submitted. Keep the remaining invoices pending with that reason and without counting an attempt. After a final positive SMTP response, set `sent` and `sent_at` and clear `last_error`. After an explicit rejection, restore `pending` and save a sanitized error. Treat only failures to connect, sign in, or negotiate TLS and explicit 4xx or 5xx replies as certain.
7. If acceptance is unknown, such as a lost connection after transmission without a final response, set `uncertain`. On the next writer startup, after acquiring the lock, convert any leftover `sending` rows to `uncertain`. Show these in the outbox and never retry them automatically.

### Resolving an uncertain delivery

Check the destination first. If receipt is confirmed, `resolve ID --sent` records `sent` using the last attempt time as the submission timestamp, or the current time if the database has no recorded attempt. Otherwise, `resolve ID --retry` allows another attempt by setting `pending`. An explicit `resend` requeues a selected sent invoice and processes it immediately in isolation. Keep the previous `sent_at` until the next confirmed success. The table records the latest outcome and an attempt count rather than a complete attempt history.

**Delivery guarantee.** A `sent` record means the SMTP server accepted the message or the user manually confirmed delivery. It cannot prove downstream forwarding or successful import. SMTP and SQLite cannot share a transaction, so exactly-once delivery cannot be guaranteed.

SMTP sign-in uses a username and password. Providers that require OAuth are outside the first release. Microsoft has [announced](https://techcommunity.microsoft.com/blog/exchange/reminder-smtp-auth-basic-authentication-will-be-disabled-by-default-soon/4583078) a gradual rollout from the end of January 2027 that disables password sign-in for Exchange Online SMTP by default.

Before scheduling runs, verify the recipient's sender allowlist, attachment rules, and message size limit. For example, [Lexware Office](https://help.lexware.de/de-form/articles/617947-belege-per-e-mail-an-lexware-office-senden-anleitung-fur-belegsender) currently requires an approved sender, rejects password-protected documents, and limits total email size to 20 MB. Check one real invoice at the destination. A test message without an attachment cannot verify document processing.

### Failure notifications

A failed scheduled run is easy to miss on a desktop computer. If `run` or `send` ends with exit code `1` without an interactive terminal or `--json` and a `mail` block exists, send one summary email to `notify`. It goes to `to` only if the configuration sets the same address for both.

- Use a distinct subject, such as "invoice2mail: action needed". List each affected account or delivery, a sanitized error, and the command that resolves it. For mail that the configuration no longer permits, this is an interactive `invoice2mail send`. Attach no invoices and include no secrets or portal responses.
- Send the message directly after both phases. Do not record it in the outbox or retry it. A persistent problem produces one message per scheduled run until it is resolved.
- If the notification cannot be sent, for example because the keyring is locked or SMTP itself is failing, log that and keep exit code `1`. These failures remain visible only in the diagnostics.
- If the invoice history cannot be opened, send a fixed text. After an interrupt, or if state can no longer be recorded reliably, send nothing.
- `download` never contacts SMTP, and a dry run never sends mail, so neither sends notifications. Interactive runs show errors in the terminal instead.

## 7. Migration and operation

- Use a fresh database in a separate location when switching from Papermill. If the legacy `uploaded_invoices` table exists, stop with a migration notice. A previous sink delivery does not establish email submission. Leave Papermill's configuration and database untouched.
- Set each account's `since` to the first invoice date that still needs processing. Review the queue before the first send. If only some invoices from that day were already handled, reconcile them manually before enabling automated delivery.
- Back up the configuration, archive, and SQLite database together while invoice2mail is not running. Include `state.db-wal` if it exists. A restored older database cannot know what was sent after the backup. Invoices whose PDFs are still in the archive become `uncertain`. If the PDFs are missing too, they are downloaded and sent again. If a populated archive has no corresponding database, block the first write and explain how to restore the database or select a new archive. PDFs alone cannot reconstruct delivery history.
- Standard input that is not a terminal marks a run as unattended. `--unattended` states it explicitly, which a scheduled task on Windows needs because its window counts as a terminal. `--log-file PATH` adds timestamps and writes the output to a file as well, including failures before the database opens. At 1 MB the file moves to `PATH.1`. If the log cannot be written, the run continues. After a successful interactive run, schedule a daily `invoice2mail` run in the same user session and monitor its exit code and diagnostics. Never log credentials, tokens, PDF contents, or full portal responses. Create the archive, database, and any log files so that only the current user can read them where the platform supports it. Keep real configuration, archives, and local state out of version control.

## 8. Acceptance criteria

| Scenario | Expected outcome |
|---|---|
| Invoices before, on, and after the start date | Only the latter two qualify |
| Second run with an unchanged list | No further PDF downloads or emails |
| Two invoices on the same day, one fails | Keep the successful record and retry only the failed item |
| An eligible older invoice appears late | Discover it despite newer records |
| Personal account with `send_mail: false` | Archive only, with no retroactive delivery after enabling mail |
| Crash during file write | No incomplete PDF at the final path |
| Crash after publication and before SQLite commit | Verify and register the existing copy as `uncertain`, or `disabled` for an archive-only account |
| Older database restored beside a newer archive | Previously archived invoices become `uncertain` and are not sent automatically |
| SMTP rejects a message | Keep the PDF and retry via `send` without a portal login |
| SMTP outcome unknown or crash before recording it | Block automatic retries until manual resolution |
| Archived content changes before delivery | Block delivery and show the reason in the outbox |
| Two concurrent writers | Only one can archive or send |
| Dry run | Preview without local changes or email delivery |
| Platform defaults and path overrides | Resolve the correct configuration, database, and archive paths on all three operating systems |
| First interactive run and repeat run | Store verified passwords once and reuse them while valid |
| Two O2 accounts | A device credential issued or refreshed for one account never changes the other's entry |
| Rejected replacement or expired session | Preserve the existing password |
| Locked keyring | Local status and outbox queries work. Without a terminal, secret-dependent operations report the problem within 30 seconds |
| Scheduled run requiring SMS | Report the account without requesting an SMS or waiting for input, and continue independent work |
| Session rejected during a run | Sign in again once and keep the saved password |
| Scheduled run fails for one account | Process the other accounts, then send one summary to `notify` only |
| Failure notification cannot be sent | Log the problem and keep exit code `1` |
| Missing SMTP password without a terminal | Keep the invoice queued for a later interactive send |
