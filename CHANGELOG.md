# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Desktop app for Linux, macOS and Windows: overview, invoices, history, setup, settings, help and About window. It starts the bundled command line program. The signed Mac test is still open.

### Fixed

- Start the desktop app without a generic failure when several requests would otherwise overlap.
- Open the invoice folder dialog in the desktop app without hanging the window on macOS.
- Build the Linux ARM64 release program. GCC outline atomics in vendored libdbus left the musl link without `__aarch64_ldadd4_sync`.

## [0.3.0] - 2027-01-02

First release as invoice2mail, a fork of [Papermill](https://github.com/DASPRiD/papermill) 0.2.0. Tested with a real O2 account on macOS. Vodafone, and real use on Windows and Linux, are untested. The programs are not signed.

### Added

- Remove saved passwords with `forget`, start from scratch with `reset` and apply database updates with `update-database`.
- Show the paths in use with `settings show`. The planned app can change the configuration with `settings save`, which keeps comments.
- Mark scheduled runs with `--unattended` and keep a log with `--log-file`. On Windows, this replaces `cmd.exe` and `< NUL`.
- Test the setup with `check account`, `check mail` and `check folder`, and list recent runs with `runs`.
- Added `--json`, which exchanges progress, questions and results as [JSON messages](docs/app-interface.md) for the planned desktop app.
- Documented the first run, recovery, backup and scheduling on macOS, Linux and Windows.
- Added [an example configuration](config.example.toml) for invoice2mail.
- Archive O2 and Vodafone PDFs with `download`, preview with `download --dry-run` and inspect `status`, `status --list` or `outbox`.
- Deliver queued invoices with `send` and preview them with `send --dry-run`. Decide uncertain deliveries with `resolve` and repeat one with `resend`.
- Download and deliver in one step with `invoice2mail` or `invoice2mail run`. Without a terminal, a failed run or send reports its problems in one email to `notify`.
- Ask in a terminal whether to discard queued mail after an account was removed, its mail was disabled or the recipient changed. The PDFs stay in the archive.
- Save every run with its outcome and errors. `status` shows the latest one.
- Check the SMTP settings with `test-mail`. Connections require TLS with a verified certificate. The SMTP password is saved in the keyring after the first successful sign-in.

### Changed

- Sender, recipient and `notify` may be the same mail address.
- Renamed the package, executable and release archives to `invoice2mail`. Start with a separate configuration, database and empty archive. Existing Papermill data and keyring entries are left alone.
- Open the keyring only when needed. Background access times out after 30 seconds. Help works without an available keyring.
- The SMS prompt names the configured account.
- Retry a rejected session once. Saving new or replacement passwords requires successful portal authentication before saving credentials.
- Store O2 device credentials separately for each account and login. The first interactive run may require SMS verification again.

### Removed

- Removed Papermill setup wizards, sink bindings, Paperless uploads, transfer and `mark`.
- Removed the optional `papermill-trace` recorder and its `trace` feature to eliminate the vulnerable `zip` dependency. Invoice downloads are unchanged.

### Fixed

- Report missing invoice documents and skip conflicting references while processing other invoices. Repeated references appear once.
- Keep saved passwords when a portal session expires. Stop before requesting an O2 SMS without an interactive terminal.

### Security

- Removed the unused asynchronous Linux Secret Service backend and its unmaintained dependencies. The CLI keeps the same credential stores and entry names.
- Leave the keyring unchanged during previews and retain saved passwords after failed replacements.
- Removed raw portal response dumps and sensitive HTTP diagnostics.

- Updated dependencies with known vulnerabilities.

## [0.2.0](https://github.com/DASPRiD/papermill/compare/v0.1.0...v0.2.0) - 2026-05-23

### Added

- [**breaking**] multi-instance, multi-sink architecture

### Other

- *(release-plz)* use git tags as version baseline
- rewrite README for multi-sink architecture
- *(cd)* build macOS aarch64 and Windows x86_64 release binaries
- release v0.1.0 ([#7](https://github.com/DASPRiD/papermill/pull/7))

## [0.1.0](https://github.com/DASPRiD/papermill/releases/tag/v0.1.0) - 2026-05-22

### Fixed

- *(ci)* bump create-github-app-token to v3 for client-id support

### Other

- *(deps)* bump GitHub Actions and Cargo dependencies
- group all dependabot updates per ecosystem into single PRs
- set up GitHub Actions workflows for CI and release automation
- Initial commit
