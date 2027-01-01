# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Added [an example configuration](config.example.toml) for the upcoming invoice2mail CLI. The current Papermill commands still use their original configuration.

### Changed

- Open the keyring only when needed. Background access times out after 30 seconds. Help works without an available keyring.
- Retry a rejected session once. Setup and password replacement now require successful portal authentication before saving credentials.
- Store O2 device credentials separately for each account and login. The first interactive run may require SMS verification again.

### Removed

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
