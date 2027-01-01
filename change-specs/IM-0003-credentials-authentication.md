---
status: accepted
updated: 2027-01-01
---

# IM-0003: Credentials and authentication

- **Type:** Change
- **Previous step:** [IM-0002](IM-0002-provider-interface.md)
- **Next step:** [IM-0004](IM-0004-application-configuration.md)
- **Target:** [invoice2mail specification](../SPEC.md)

## Summary

Reuse verified passwords and O2 device credentials through the desktop keyring. Limit interaction to operations that actually require it.

## Motivation

An expired session can currently cause a stored password to be deleted. A background run can request an SMS that nobody can enter.

## Scope

Use the error categories from IM-0002. Cover portal credentials, O2 device recognition, and the storage interface for SMTP. SMTP authentication follows in IM-0008. No alternative password stores or credentials commands.

## Behaviour

Open the keyring on demand. Distinguish a missing entry from a locked store. Prompt with hidden input only at a terminal. Save a new password after successful authentication. On explicit rejection allow one interactive replacement attempt. Retain the previous entry on failure.

Submit a password once per login attempt. Treat another password prompt as rejection. For a rejected session, sign in again once with the same credentials, then stop the account if that fails. Check for a terminal before requesting an SMS.

## Technical approach

Keep storage and retry policy outside providers. Scope new entries under `invoice2mail` by provider, account and login, with a separate device entry. Scope SMTP passwords by host, port and username. Keep inherited Papermill entries separate during the transition. Prefer a refreshed device credential even when cookie scope changes.

Enforce the 30-second limit for noninteractive keyring access, including process shutdown. Verify with a simulated stalled backend. Use an isolated test store and a controlled clock.

## Privacy and security

Never echo secrets or persist SMS codes. A preview may prompt but never modifies the keyring. Report a failed device credential write to the user.

## Acceptance criteria

- Missing credentials prompt only interactively. A subsequent successful run reuses verified entries.
- A rejected replacement or expired session preserves the old password. A second session failure stops retries.
- Two O2 accounts never overwrite one another. A refreshed device credential replaces the old value.
- A scheduled run requests no SMS and times out on locked keyring access within 30 seconds.
- Help and local-only commands need no keyring initialization. Preview leaves all entries unchanged.

## Doc updates

Update `ARCHITECTURE.md`, `SECURITY.md` where relevant, and `CHANGELOG.md`. Document any required change to the keyring dependency reviewed in IM-0001.

## Implementation notes

- The inherited CLI looks up the current login by provider and instance until the configuration supplies it. With no login entry it can read the legacy Papermill credentials. New secrets use scoped invoice2mail entries. The old shared O2 device entry is ignored.
- The keyring dependency remains at 4.0.x. A dedicated native thread bounds noninteractive access without making Tokio wait for a stalled call at shutdown. A timeout ends the wait, but cannot cancel a native operation already in progress.
- Tests use an isolated store, synthetic cookies and a stalled worker in a subprocess with a simulated deadline. Native keyring access, live logins and scheduled runs on the three platforms remain unverified.
