# Architecture

This document describes the code **as it exists in this repository today**. The rewrite builds on [Papermill v0.2.0](https://github.com/DASPRiD/papermill/tree/v0.2.0). The package and commands still use the name `papermill`.

| Document | Question it answers |
|---|---|
| `ARCHITECTURE.md` | How does the code work now? |
| [`SPEC.md`](SPEC.md) | What should invoice2mail do? |
| [`PAPERMILL-REVIEW.md`](PAPERMILL-REVIEW.md) | Why does the plan depart from Papermill? |

Update this file in the same pull request as any change that makes a statement here untrue. Once the specification is implemented, this file describes invoice2mail.

## Overview

Papermill is a single-binary Rust CLI (edition 2024, Tokio). A **source** signs in to a provider portal and downloads invoices. A **sink** delivers them to a destination. A **binding** connects one source instance to one sink instance and holds the settings for that pair.

```mermaid
flowchart LR
    CLI[cli.rs] --> CFG[config.rs<br/>config.toml]
    CLI --> TR[transfer.rs / mark.rs]
    SETUP[setup/] --> CFG
    CLI --> SETUP
    TR --> SRC[Source trait<br/>vodafone, o2]
    TR --> SNK[Sink trait<br/>filesystem, paperless]
    TR --> DB[(state.rs<br/>state.db)]
    SETUP --> CRED
    CLI --> CRED[credentials.rs / keystore.rs<br/>OS keyring]
    CRED --> SRC
    SNK --> CRED
    SRC --> PORTAL((Provider portals))
    SNK --> OUT((Directory or Paperless-ngx))
```

The active Papermill CLI processes accounts sequentially in one process. It has no daemon, scheduler, process lock or retry with backoff.

## Modules

| Path | Responsibility |
|---|---|
| `src/main.rs` | Set up logging, install the Ctrl-C handler, run the CLI, map any error to exit code 1 |
| `src/cli.rs` | Define commands, select source instances, build sinks and print results |
| `src/transfer.rs` | Transfer loop: list, skip known invoices, download, deliver, record |
| `src/mark.rs` | Record listed invoices as delivered without downloading them |
| `src/state.rs`, `migrations/` | Inherited Papermill delivery records |
| `src/invoice2mail/archive/` | PDF checks, publication and verified delivery reads, compiled in tests until IM-0007 |
| `src/invoice2mail/state/`, `migrations-invoice2mail/` | Separate invoice history, delivery transitions and writer lock, compiled in tests until IM-0007 |
| `src/config.rs` | Inherited Papermill TOML model, instance name validation, load and save, platform paths |
| `src/invoice2mail/` | New CLI and read-only configuration parser, compiled in tests until IM-0007 |
| `src/credentials.rs` | Resolve credentials, retry sign-in and persist verified secrets |
| `src/keystore.rs` | Lazy OS keyring access, scoped keys and noninteractive deadlines |
| `src/http.rs` | Shared `reqwest` settings: 10 s connect timeout, 60 s total timeout, browser user agent |
| `src/shutdown.rs`, `src/tty.rs` | Ctrl-C flag and the check for an interactive terminal |
| `src/sources/` | `Source` trait, `sources!` registration macro, provider clients, source wizard |
| `src/sinks/` | `Sink` trait, `sinks!` registration macro, destinations, sink wizards |
| `src/setup/` | Interactive menus for sources, sinks, and bindings |

## Core interfaces

`Source` (`src/sources/mod.rs`) has two asynchronous operations:

- `list_invoices(since)` returns a `Listing` with valid invoices and individual document issues. Transfer and mark report the issues and process the remaining invoices.
- `download_invoice(invoice)` returns `InvoiceContent { bytes, filename, content_type }`. It uses the document lookup from the latest successful listing on that instance. Starting another listing clears the lookup.

The CLI and setup wizard call `credentials::Account::run`. It resolves credentials and passes them, the optional O2 device credential and permission to interact to `SourceKind::build`. The provider signs in and discovers contracts. Outside previews, the caller saves newly issued device credentials and verified passwords. A failed write stops the operation. Neither portal client accesses the keyring.

`SourceError` distinguishes password rejection, session rejection, required verification and other failures. A 401 on password submission or a repeated O2 password prompt signals password rejection. A 401 or 403 from an authenticated API signals session rejection.

`Sink` (`src/sinks/mod.rs`) has one operation. `deliver(context)` returns a receipt with an optional reference.

## invoice2mail configuration during the transition

[IM-0004](change-specs/IM-0004-application-configuration.md) introduces a separate parser for the [example configuration](config.example.toml). The Papermill executable still uses its existing CLI and configuration. IM-0007 will connect the new parser to the entry point.

`Request::parse` validates command options, reads the selected TOML file and checks the account filter and mail requirements. It returns Clap errors with exit code 2 for invalid input. It never opens the keyring, contacts a provider or creates files. TOML diagnostics omit input lines and values.

`directories::BaseDirs` supplies the home, configuration and local data directories, including Linux XDG overrides and separate Windows roaming and local roots. Relative archive and database paths start at the configuration file's parent. Each account receives a fixed inclusive start date. Mail settings accept single bare ASCII addresses. The effective notification address defaults to the sender and must differ from the invoice recipient, ignoring ASCII case.

## Commands

| Command | Behavior |
|---|---|
| `transfer <source>`, `--all`, `--kind <kind>` | Deliver new invoices. `--dry-run` skips PDF download, delivery, and upload records |
| `mark <source>`, `--all`, `--kind <kind>` | Record invoices as delivered, optionally only up to `--until <date>` |
| `setup` | Edit configuration and credentials interactively |

With `--all` or `--kind`, a failing source does not stop the others. The process exits with 1 if any source failed.

## Transfer flow

1. `main` starts the CLI. Help and local operations need no keyring initialization.
2. `cli` loads the configuration, opens the database, and runs pending migrations. Both database steps also happen in a dry run.
3. Sinks for the source's bindings are built. Paperless reads its token from the keyring.
4. The source is built, which signs in to the portal.
5. `state.last_issued_date` returns the newest issue date recorded for the source across all sinks. The listing is limited to invoices on or after that date.
6. For each invoice, in the order the portal returned it, the loop looks up which sinks have no record. If there are any, it downloads the PDF once, delivers it to each, and inserts one row after each delivery.
7. On a rejected session during login, listing or download, the account signs in again once with the same credentials and repeats the operation. Already recorded deliveries are skipped. A second session rejection or another operation error stops that source.
8. Only explicit password rejection during login allows one interactive replacement. The previous password stays in the keyring until authentication succeeds. A dry run may prompt but never writes passwords, login names or device credentials.

Ctrl-C sets a flag that is checked between invoices. The current invoice finishes first, and an interrupted run exits with 0 if nothing failed.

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

Both clients filter by issue date before reporting missing documents. `src/sources/listing.rs` collects candidates across all contracts of one source instance. For a given invoice number, Vodafone compares the billing account URN and document ID. O2 compares the subscription ID and document type. Identical references collapse into one invoice. A conflict excludes that number from both the listing and the download lookup, even if it recurs. Neither client checks PDF integrity.

The O2 chain allows at most 12 steps and submits the password once. The cookie store tracks device cookies issued by the O2 login and portal hosts during sign-in, including redirects. A changed domain or path cannot hide a refresh behind the preloaded cookie. Without interactive permission it stops before requesting an SMS or prompting for a code. Provider diagnostics omit raw HTTP bodies, headers, request URLs and unrecognized stage names. Decoding errors do not write response files.

## Destinations

- **Filesystem:** Renders a path from root, optional subdirectory, optional year, and a file name template with `{date}`, `{number}`, and `{source}` (the provider kind). It writes directly to the final path. An existing file counts as a successful delivery.
- **Paperless-ngx:** Uploads through the REST API and records the returned task ID. It does not wait for Paperless to finish processing the document.

## Persistent data

| Data | Location |
|---|---|
| Configuration | `config.toml` in the platform configuration directory from `directories::ProjectDirs("de", "dasprids", "papermill")` |
| State | `state.db` in the corresponding data directory, in WAL mode |
| Secrets | OS keyring, services `invoice2mail` and legacy `papermill` |

The keyring opens on first access. Only a missing entry allows a prompt. In a background run a native worker handles each access with a 30-second deadline. After a timeout, further keyring calls fail immediately for that process. The runtime can exit without joining a blocked worker. On first use, `src/keystore.rs` registers the platform store directly with `keyring-core`. [FIX-0001](change-specs/FIX-0001-platform-credential-stores.md) preserves the empty configuration previously passed by the `keyring` wrapper.

| Platform | Native store | Dependency |
|---|---|---|
| Linux | Secret Service over synchronous D-Bus | `dbus-secret-service-keyring-store` with `crypto-rust` and `vendored` |
| macOS | User Keychain | `apple-native-keyring-store` with `keychain` |
| Windows | Credential Manager | `windows-native-keyring-store` |

New entries use the `invoice2mail` service. Keys consist of a purpose and a SHA-256 digest of length-prefixed UTF-8 fields. Portal passwords and O2 device credentials have separate purposes and include provider, instance and login. The reserved SMTP key uses host, port and username.

Until the configuration supplies usernames, a separate login entry identifies the current username by provider and instance. If absent, the Papermill CLI can read its legacy `source:<instance>` JSON. Normal runs leave those entries untouched. The old shared `source:o2:device-jwt` is ignored. Paperless continues to use `papermill` entries named `sink:<instance>`.

The inherited Papermill database has one application table.

```sql
uploaded_invoices (
    source_id, sink_id, external_id,   -- primary key
    sink_reference,                    -- path, Paperless task ID, or 'manually-uploaded'
    invoice_issued_at, uploaded_at
)
```

A row means that one invoice reached one sink. Failed attempts, checksums, and invoice numbers separate from the external ID are not stored.

### invoice2mail state during the transition

The [invoice2mail migration](migrations-invoice2mail/20270101000000_invoices.sql) is independent of Papermill migrations. The active CLI continues to use the inherited store until IM-0007. The new store uses one `invoices` row per account, provider and external ID. A separate unique constraint protects the relative PDF path. Each row keeps the original invoice number as text, issue date, SHA-256 checksum, UTC archive time, recipient, delivery state, attempts, timestamps and a fixed diagnostic. SQLx tracks migration checksums separately.

- A reader opens an existing database read-only and verifies migration versions and checksums. A preview with no database warns and assumes empty history. Status totals, detailed lists and the pending and uncertain outbox query the database independently of configured accounts.
- A writer holds an exclusive OS lock on a sibling file such as `state.db.lock` for its entire lifetime. Keep one writer across download and send. The file stays in place after the OS releases the lock. New files use mode 0600 and new directories 0700 on Unix.
- Before migration, the writer inspects existing databases read-only and rejects Papermill's `uploaded_invoices`. Without an invoice schema, an archive containing files other than the state file and its lock blocks initialization. Restore the matching database or use an empty archive.
- New rows start as `disabled` or `pending`. Verified existing files without a row start as `uncertain` if mail is enabled. A disabled row has no recipient or delivery transition. A guarded update claims a pending invoice as `sending` and counts the attempt. Acceptance records `sent`, rejection restores `pending`, and an unknown outcome records `uncertain`. The next writer converts abandoned `sending` rows to `uncertain` before returning. Only explicit confirmation or retry resolves uncertainty. Resending preserves the previous submission timestamp until confirmation.
- Insertions and guarded transitions commit before returning. No transaction spans a portal or SMTP operation.

### invoice2mail PDF archive

[IM-0006](change-specs/IM-0006-pdf-archive.md) adds local archive operations. The active Papermill filesystem sink remains unchanged. IM-0007 will connect portal downloads, publication and the invoice store.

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

Unit tests cover configuration parsing, file name handling, source registration, wizard action IDs, and the O2 proof of work. Synthetic provider tests cover listing, error classification, O2 interaction and response diagnostics. An isolated store and simulated portal exercise retries and secret persistence. A subprocess tests shutdown with a stalled worker and a simulated deadline. Live portals and native keyrings remain unverified.
