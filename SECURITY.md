# Security policy

invoice2mail signs in to customer accounts, stores credentials in the operating system's credential store and handles invoices. Please report security problems privately.

## Credential handling

The CLI stores verified portal passwords, the SMTP password and O2 device credentials separately in the operating system keyring. Mail is sent only over TLS with a verified certificate. A preview never updates credentials. If a scheduled run reports a locked keyring, unlock it in the intended desktop session and retry interactively. O2 may require a new SMS verification because the old shared Papermill device credential is ignored. Never include a device credential or verification code in a report.

## Supported versions

invoice2mail has no release yet. Until the first one, fixes are made on `main` only. After that, only the latest release receives security fixes.

Problems in the original project belong to [Papermill](https://github.com/DASPRiD/papermill). If one also affects this fork, please report it here too.

## Reporting a vulnerability

**Please do not report security vulnerabilities through public issues or pull requests.**

1. Go to the repository's **Security** tab.
2. Click **Report a vulnerability**.
3. Describe the issue, how to reproduce it and its possible impact. Leave out real credentials and invoices.

What to expect:

- an acknowledgement within 7 days,
- an assessment and, if confirmed, a plan for a fix,
- credit in the release notes, unless you prefer to stay anonymous.

Please give us reasonable time to fix the issue before disclosing it publicly.

## Scope

Relevant are, for example:

- passwords, cookies, tokens or SMS codes appearing in logs, output or files,
- credentials or invoices being sent to a wrong or insufficiently verified server,
- invoices being emailed to an address that was not configured,
- content from a portal writing files outside the configured folders,
- weaknesses in the release workflow or the published files.

Not in scope are vulnerabilities in the portals of O2 and Vodafone; please report those to the provider.

## How the project handles security

- `cargo deny` checks dependencies for known vulnerabilities, licenses and sources on every Dependabot update, weekly and before every release.
- CodeQL scans the code weekly and before every release.
- GitHub Actions are pinned to commit SHAs. The release workflow uses no secrets besides its own token.
