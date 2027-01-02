---
status: proposed
updated: 2027-01-02
---

# IM-0022: Local macOS build of the desktop app

- **Type:** Change
- **Previous step:** [IM-0016](IM-0016-app-foundation.md)

## Summary

Signed test builds of the desktop app on a Mac show whether a password saved through the app can be read by a scheduled run, and whether both can reach an invoice folder in Google Drive.

## Motivation

The command line program is in daily use. The app brings its own copy of that program. On macOS the keyring and some folders trust a signed program. If the bundled copy cannot read the saved passwords or the archive folder, the approach of the app has to change before more screens are built.

This work was an acceptance criterion of [IM-0016](IM-0016-app-foundation.md). It is moved here so that the foundation of the app can proceed without a local signed Mac build.

## Scope

- Signed test builds of the app on the maintainer's Mac.
- Access to saved passwords from the app and from a scheduled run, also after an update to a newer build.
- Access to an invoice folder in Google Drive from both.
- The switch from the existing unsigned copy of the command line program to the bundled one, and the questions macOS asks.

Not included: the screens of the app, installers for a release, and signing credentials. The maintainer sets the Apple credentials.

## Behaviour

- A password saved through the app is read by a scheduled run without a question.
- The same holds after an update to a newer signed build.
- An invoice folder in Google Drive can be written and read by the app and by the scheduled run.
- The switch from the existing unsigned copy is tried, and the questions macOS asks are written down.
- If a test fails, the approach is settled before the app continues.

## Technical approach

The app packages the command line program as an external binary and signs it with the app, see [IM-0016](IM-0016-app-foundation.md). The schedule starts that bundled copy directly.

## Privacy and security

The tests use the maintainer's own account and folders, and only when the maintainer asks for them. Passwords, cookies and SMS codes are not logged.

## Acceptance criteria

- Signed test builds on a Mac show: a password saved through the app can be read by a scheduled run without a question, also after an update to a newer build. Access to an invoice folder in Google Drive works for both.
- The switch from the existing unsigned copy to the bundled one is tested, and the questions macOS asks are documented. If the tests fail, settle the approach before continuing.

## Open questions

- Whether the maintainer can sign a local test build before the release credentials of [IM-0020](IM-0020-app-release.md) are in place.

## Doc updates

`HANDOVER.md`, `STATUS.md`. After the tests: the questions macOS asked, in this spec or in `HANDOVER.md`.
