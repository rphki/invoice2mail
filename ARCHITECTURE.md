# Architecture

The Cargo package and executable are `invoice2mail`. The desktop app lives in `src-tauri/` and `app/`. [SPEC.md](SPEC.md) describes the target.

## Desktop app

The app is a remote control. `src-tauri` starts the bundled command line program with `--json`, forwards questions and shows the results. It never reads the database or the configuration file. `app/` is the React interface. The interface runs one command of that program at a time. The schedule of the system starts the same bundled program with `--unattended` and `--log-file`. `cargo build` at the root still builds only the command line program.

## Commands and configuration

`src/main.rs` sets up diagnostics on stderr and dispatches through `src/invoice2mail/mod.rs`. `run` is the default command. See the [example](config.example.toml).

| Module | Responsibility |
|---|---|
| `workflow.rs` | `run`, `download` and `send`: one history, both phases, totals, failure notification |
| `download.rs` | portal phase |
| `delivery.rs` | SMTP phase, `resolve` and `resend` |
| `discard.rs` | question about queued mail that the configuration no longer permits |
| `mail/` | message encoding, SMTP client, `test-mail` |
| `settings.rs` | shows the configuration and, for the app, edits it with `toml_edit` and replaces the file atomically |
| `reset.rs` | `forget`, `reset`, `reset --trial` and `update-database` |
| `check.rs` | tests of an account, the mail server and a folder, also with unsaved settings from the app |
| `notify.rs` | text and submission of the failure notification |
| `report.rs` | queries for `status`, `outbox` and `runs` |
| `results.rs` | result types and live updates of every command |
| `console.rs` | prints results as text |
| `json.rs` | the same results as [JSON messages](docs/app-interface.md) for the desktop app, with a mapping of its own |
| `state/`, `archive/` | SQLite history and PDF files |

`Request::parse` validates command options, reads the selected TOML file and checks the account filter and mail requirements. It returns Clap errors with exit code 2 for invalid input. It never opens the keyring, contacts a provider or creates files. TOML diagnostics omit input lines and values.

`directories::BaseDirs` supplies the home, configuration and local data directories, including Linux XDG overrides and separate Windows roaming and local roots. Relative archive and database paths start at the configuration file's parent. Each account receives a fixed inclusive start date. Mail settings accept single bare ASCII addresses. The effective notification address defaults to the sender and may equal the invoice recipient.

`src/log.rs` copies the text output and the diagnostics to the file from `--log-file`. `Request::parse` opens it before it reads the configuration. Lines go through its macros `out!` and `err!`.

## Data flow

1. `workflow.rs` opens one state writer and holds it across both phases. A preview uses an optional reader. `send`, `resolve` and `resend` never initialize a database. Each selected account authenticates through `src/credentials.rs` and lists invoices from its inclusive start date. A rejected session permits one fresh login. The retry skips items already processed in this run.
2. Process invoices by date and number. For a known identity check the stored file exists and report missing files without changing delivery state. For new identities check path ownership, then download, validate and publish before inserting a row. A preview only lists prospective actions.
3. A matching existing PDF without a row requires a fresh provider copy for comparison. With mail enabled it enters the outbox as uncertain with zero attempts. Newly published PDFs enter as pending. Local-only accounts always register disabled rows.
4. Individual failures allow independent work to continue. Database errors stop further external work. `report.rs` reads SQLite directly without portal or keyring access. Unfiltered reports include historical accounts removed from the configuration.
5. With a user present, `run` and `send` first call `discard.rs`, before any portal or mail server is contacted. It groups the pending and uncertain rows that `authorize` in `delivery.rs` refuses by account and cause, and asks about each group. Declining ends the command and records the run as `interrupted`.
6. `delivery.rs` takes a snapshot of the pending rows in scope, ordered by issue date and ID. For each row it checks the account, its `send_mail` flag and the recipient, reads the verified PDF bytes and encodes the message. Only then does it connect. A local problem or an outage stores a reason without counting an attempt. After one failed connection, the remaining rows keep the same reason.
7. Directly before submission the row becomes `sending`. The reply decides between `sent`, `pending` and `uncertain`. If a state update fails, sending stops and the next writer marks the row as uncertain.
8. If an unattended `run` or `send` fails, `notify.rs` sends one summary directly. It is not queued. An interrupt or an unreliable state suppresses it. A second interrupt ends the process at once.

## Results

Commands return data. `run`, `download`, `send` and `resend` also pass every `Update` to a listener while they work, because a run can take minutes. `Reporter` builds the returned `RunResult` from the same updates. `console.rs` prints both and derives the exit code. With `--json`, `json.rs` does the same. It ignores a closed output, so that a run still records what it did. Reasons are sanitized before they enter a result. `src/reason.rs` pairs each text with a stable code for the app. A `Reason` can travel inside an `anyhow::Error`; an error without one gets the fallback of the place that reports it.

## Questions to the user

`src/prompt.rs` defines how the program asks for a portal password, an SMS code, the SMTP password or a confirmation. `src/tty.rs` implements it for the terminal. `main.rs` passes `Option<&dyn Prompt>` down, and `None` means unattended: standard input is not a terminal, or `--unattended` is set. That one value controls prompts, SMS requests, the 30-second keyring limit and the failure notification. Another front end supplies its own implementation. With `--json`, `json/channel.rs` writes the question and a thread reads the answers from standard input. The end of the input cancels an open question and stops the run like an interrupt.

## SMTP

`mail/smtp.rs` uses the connection type of `lettre` instead of its transport, so each stage has its own error class. Submissions are never repeated.

| Stage | Failure | Result |
|---|---|---|
| connect, TLS or STARTTLS, sign in | any | not submitted, the invoice stays pending |
| submission | explicit 4xx or 5xx reply | pending, with the SMTP code |
| submission | anything else, including the ten-minute limit | uncertain |

Certificates are verified by the operating system's verifier. There is no plaintext fallback. Reply 535 permits one interactive password replacement. The keyring is updated only after a successful sign-in. A session is reused for later messages after a `NOOP` check. Server replies never reach logs or the database because they can quote logins. The size limit is 20,000,000 encoded bytes or the smaller advertised `SIZE`.

## Providers

### Where our knowledge of the portal APIs comes from

invoice2mail inherited its knowledge of the MeinVodafone and Mein O2 HTTP interfaces from the [Papermill v0.2.0 clients](https://github.com/DASPRiD/papermill/tree/v0.2.0/src/sources). Papermill's [documented method](https://github.com/DASPRiD/papermill/blob/v0.2.0/README.md#extending) for studying a portal is to record Chromium network traffic with `papermill-trace`. The requests and responses show how the portal signs in, lists invoices and downloads documents. The history does not identify how each endpoint was discovered.

The Rust clients make the requests directly during normal use. Neither Chromium nor the recorder is required to download invoices. The repository contains no provider guarantee that these interfaces will remain stable. A portal change can break a client even when the website still works in a browser.

### When O2 or Vodafone changes a portal

First check [upstream Papermill](https://github.com/DASPRiD/papermill) for a fix. We keep the original provider directories so we can compare the affected files and port just the relevant changes to our adapter. Verify the fix with synthetic test data. Keep raw traffic, credentials and customer data out of the repository.

| Question | Vodafone | O2 |
|---|---|---|
| How does sign-in work? | [auth.rs](src/sources/vodafone/auth.rs) | [auth.rs](src/sources/o2/auth.rs) |
| How are accounts, invoices, and documents requested? | [client.rs](src/sources/vodafone/client.rs) | [client.rs](src/sources/o2/client.rs) |
| Which response fields does the client expect? | [schemas.rs](src/sources/vodafone/schemas.rs) | [schemas.rs](src/sources/o2/schemas.rs) |
| How are portal records mapped to invoices? | [mod.rs](src/sources/vodafone/mod.rs) | [mod.rs](src/sources/o2/mod.rs) |

### Why we retired the trace tool

[FIX-0002](change-specs/FIX-0002-retire-trace-tool.md) removed the optional `papermill-trace` binary and its Cargo feature ahead of the application switch. The recorder pulled in `zip` 8.6.0 through `chromiumoxide` and `chromiumoxide_fetcher`. The GitHub audit reported eight vulnerabilities in that version. Normal downloads use neither the recorder nor its dependencies. The [local audit](deny.toml) now covers all features, matching GitHub.

If upstream becomes unavailable, this fork's Git history preserves the [original recorder](https://github.com/rphki/invoice2mail/blob/a6ef8f04df88a0ab6b74adc659991aa3390baf8d/src/bin/papermill-trace.rs) and [matching Cargo manifest](https://github.com/rphki/invoice2mail/blob/a6ef8f04df88a0ab6b74adc659991aa3390baf8d/Cargo.toml). Before reusing that code, review compatibility, dependency security and the risk of recording sensitive data. Do not restore the audit exception.

### Current provider behaviour

| | Vodafone | O2 |
|---|---|---|
| Sign-in | Session start, then OAuth authorization code with PKCE | Multi-step callback chain with proof of work, password, and optional SMS code |
| Session | Bearer token held in memory | Cookies held in memory |
| Persisted after sign-in | Verified password | Verified password and separate per-login device credential |
| Contracts covered | Every billing account in the user info response | Active subscriptions of type `MOBILE` |
| Document chosen | All distinct references with category `invoice` and a document ID must agree | First document with a nonempty bill number and type |
| Invoice identity | Invoice number | Bill number |
| PDF transport | Base64 inside JSON | Raw bytes |

Both clients filter by issue date before reporting missing documents. `src/sources/listing.rs` collects candidates across all contracts of one source instance. For a given invoice number, Vodafone compares the billing account URN and document ID. O2 compares only the document type, because it lists one bill under every contract it covers. The first contract is used for the download. Identical references collapse into one invoice. A conflict excludes that number from both the listing and the download lookup, even if it recurs. Neither client checks PDF integrity.

The O2 chain allows at most 12 steps and submits the password once. The cookie store tracks device cookies issued by the O2 login and portal hosts during sign-in, including redirects. A changed domain or path cannot hide a refresh behind the preloaded cookie. Without interactive permission it stops before requesting an SMS or prompting for a code. Provider diagnostics omit raw HTTP bodies, headers, request URLs and unrecognized stage names. Decoding errors name the missing field or wrong type without its value and do not write response files. O2 responses are decoded like in Papermill: text first, then a generic JSON value, which tolerates repeated keys. The O2 contracts are queried after sign-in, so that a failure there keeps the verified password and device credential.

## Persistent data

Configuration and state default to `invoice2mail/config.toml` and `invoice2mail/state.db` under the platform configuration and local data directories respectively. The archive is configured separately. Papermill files and keyring entries are never imported.

### Credentials

The keyring opens on first access. Only a missing entry allows a prompt and a supplied prompt. In an unattended run a native worker handles each access with a 30-second deadline. After a timeout, further keyring calls fail immediately for that process. The runtime can exit without joining a blocked worker. On first use, `src/keystore.rs` registers the platform store directly with `keyring-core`. [FIX-0001](change-specs/FIX-0001-platform-credential-stores.md) preserves the empty configuration previously passed by the `keyring` wrapper.

| Platform | Native store | Dependency |
|---|---|---|
| Linux | Secret Service over synchronous D-Bus | `dbus-secret-service-keyring-store` with `crypto-rust` and `vendored` |
| macOS | User Keychain | `apple-native-keyring-store` with `keychain` |
| Windows | Credential Manager | `windows-native-keyring-store` |

New entries use the `invoice2mail` service. Keys consist of a purpose and a SHA-256 digest of length-prefixed UTF-8 fields. Portal passwords and O2 device credentials have separate purposes and include provider, instance and login. The reserved SMTP key uses host, port and username.

The TOML account supplies the username. A change of login selects separate credentials.

### SQLite state

The [migrations](migrations-invoice2mail) are independent of Papermill's. The store uses one `invoices` row per account, provider and external ID. A separate unique constraint protects the relative PDF path. Each row keeps the original invoice number as text, issue date, SHA-256 checksum, UTC archive time, recipient, delivery state, attempts, timestamps and a fixed diagnostic. SQLx tracks migration checksums separately.

- A reader opens an existing database read-only and verifies migration versions and checksums. A preview with no database warns and assumes empty history. Status totals, detailed lists and the pending and uncertain outbox query the database independently of configured accounts.
- A writer holds an exclusive OS lock on a sibling file such as `state.db.lock` for its entire lifetime. The file stays in place after the OS releases the lock. New files use mode 0600 and new directories 0700 on Unix.
- Before migration, the writer inspects existing databases read-only and rejects Papermill's `uploaded_invoices`. Without an invoice schema, an archive containing files other than the state file and its lock blocks initialization. Restore the matching database or use an empty archive.
- New rows start as `disabled` or `pending`. Verified existing files without a row start as `uncertain` if mail is enabled. A disabled row has no recipient or delivery transition. The delivery transitions work as follows. A guarded update claims a pending invoice as `sending` and counts the attempt. Acceptance records `sent`, rejection restores `pending`, and an unknown outcome records `uncertain`. The next writer converts abandoned `sending` rows to `uncertain` before returning. Only explicit confirmation or retry resolves uncertainty. Resending preserves the previous submission timestamp until confirmation. Discarding turns the named pending or uncertain rows into `disabled` in one transaction, which clears the recipient and diagnostic and keeps attempts and timestamps.
- The table `runs` records each `run`, `download` and `send`. `workflow.rs` writes the entry before the first external action and completes it with the outcome and the `RunResult` as JSON. The next writer marks an abandoned entry as `interrupted`. Previews write nothing.
- After an update with a new migration, readers reject the older database until a writing command has migrated it.
- Insertions and guarded transitions commit before returning. No transaction spans a portal or SMTP operation.

### invoice2mail PDF archive

- Paths use the invoice issue date, stable account name and invoice number, for example `2026/2026-07-01_o2-work_001234.pdf`. The number keeps leading zeros. Each character outside ASCII letters, digits, dot, hyphen and underscore becomes an underscore. Stored paths must match this layout before use.
- The bytes must start with `%PDF-` and contain a complete `%%EOF` within the final 1,024 bytes. These checks cannot establish readability or detect password protection. SHA-256 covers the original bytes. Delivery reads return the same bytes they verify against the stored digest.
- The writer exclusively creates a random temporary file in the year directory, writes and syncs it, then publishes a hard link at the final name. Filesystems without hard links fail safely. The operation removes its temporary name on handled errors. A hard crash can leave a temporary name behind.
- Existing targets are never overwritten. Matching checksums identify an existing copy, while differing checksums signal a conflict. Read failures stop publication. The caller must check database path ownership before registering an identical copy. Only a verified copy without a row qualifies for recovery as uncertain or local-only.
- Use a private local archive with trusted parent directories. On Linux and macOS, `rustix` opens the archive root and year without following symlinks. File operations use the open year directory descriptor. New directories use mode 0700 and files 0600, subject to the umask. Directory changes are synced.
- Windows checks for reparse points and holds directory handles without delete sharing during file operations. Files inherit the directory ACL. File data is synced, but there is no portable directory sync on Windows. The Windows implementation relies on the parent path remaining stable.

## Build, test, and release

Checks run locally with `scripts/checks.sh` and the Git hooks in `.githooks/`. GitHub Actions run only for Dependabot pull requests, weekly, on request and for a release:

- `ci.yml` runs formatting, Clippy, tests, and `cargo deny`.
- `codeql.yml` scans the code and the workflows.
- `release.yml` starts when a new version in `Cargo.toml` reaches `main`. It builds binaries for Linux x86-64 and ARM64 (musl), macOS ARM64, and Windows x86-64 and creates a draft release.

See [WORKFLOW.md](WORKFLOW.md) for the procedure.

Tests use temporary databases, private archives, simulated providers, an isolated credential store and a local TLS mail server with an invented certificate. They cover retries, recovery, preview, publication, delivery outcomes, notifications and fatal database failures. Live portals, real mail servers, native keyrings and scheduled sessions require separate verification.
