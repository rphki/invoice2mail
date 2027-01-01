# invoice2mail

Download O2 and Vodafone invoices and archive the original PDFs on Linux, macOS or Windows. This fork of [Papermill](https://github.com/DASPRiD/papermill) is being rewritten. **Email delivery is still in development.** Mail-enabled accounts queue invoices locally.

## Get started

Build with `cargo build --locked --release` and use the executable in `target/release`. Run `invoice2mail --help` for the available commands.

Create a private configuration file using [config.example.toml](config.example.toml). For a local-only archive, start with the following and replace the example username and start date.

```toml
since = "2026-01-01"
state = "state.db"

[archive]
directory = "~/Invoices"

[[accounts]]
name = "o2-personal"
provider = "o2"
username = "user@example.com"
send_mail = false
```

Choose a stable account name and a new, empty archive on a local filesystem with hard links. Keep the database and archive together in backups. Papermill configurations, databases, keyring entries and sink bindings are separate. There is no automatic migration.

```sh
invoice2mail --config config.toml download --dry-run
invoice2mail --config config.toml download
invoice2mail --config config.toml status
invoice2mail --config config.toml status --list
invoice2mail --config config.toml outbox
```

Add `--account o2-personal` to restrict any command to one configured account. Run downloads interactively first. Passwords belong in the OS keyring. O2 may require SMS verification. Linux requires a Secret Service session, macOS uses Keychain and Windows uses Credential Manager.

A preview signs in and lists invoices. It skips PDF downloads, database changes and credential writes. With no database it assumes empty history. A regular download checks every invoice from the inclusive start date, including late arrivals. It skips known invoices and reports missing PDFs. Restore missing files from backup. Never discard the database to force another download.

## Local state

Without overrides, configuration and state use the following paths. Linux respects XDG settings. Relative paths in TOML start at the configuration file's directory. Set top-level `state` explicitly to isolate a custom configuration.

| Platform | Configuration | Database |
|---|---|---|
| Linux | `~/.config/invoice2mail/config.toml` | `~/.local/share/invoice2mail/state.db` |
| macOS | `~/Library/Application Support/invoice2mail/config.toml` | `~/Library/Application Support/invoice2mail/state.db` |
| Windows | `%APPDATA%\invoice2mail\config.toml` | `%LOCALAPPDATA%\invoice2mail\state.db` |

`status` and `outbox` need an existing database and work without keyring access. Treat output as private. A verified PDF found without a database row in an existing archive is registered as `uncertain` for mail-enabled accounts. It needs review before delivery. A missing database with a populated archive blocks initialization.

Exit codes are 0 for success, 1 for operational errors or outstanding deliveries in scope and 2 for invalid input. A successful download can leave pending deliveries.

See [Architecture](ARCHITECTURE.md) for provider history and storage details, [SPEC.md](SPEC.md) for planned behaviour and [WORKFLOW.md](WORKFLOW.md) for development.

Licensed under the [BSD 2-Clause License](LICENSE).
