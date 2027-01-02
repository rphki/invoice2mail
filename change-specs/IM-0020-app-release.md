---
status: accepted
updated: 2027-01-02
---

# IM-0020: Help, installers and signing

## Progress

Help and the About window are in the app. Installers, signing and the first release of the app are still open.

- **Type:** Feature
- **Previous step:** [IM-0019](IM-0019-app-schedule.md)

## Summary

The app explains itself, installs like any other program and is released for the first time.

## Motivation

Good documentation must be where the question arises. An installer that the system warns about stops exactly the people the app is made for.

## Scope

Help in the app, About window, installers, signing and the first release of the app. Not included: automatic updates and app stores.

## Behaviour

### Help

- Short explanations next to the setting or status they belong to.
- A help screen in German and English, readable offline: how it works in five sentences, what is stored where, which data goes to whom, what each status means, what to do about each problem, backup and restore.
- Honest limits: only O2 and Vodafone, a portal change can break the download, mail providers that require OAuth do not work.

### Installation

| System | Installer |
|---|---|
| macOS, Apple silicon | `.dmg`, signed and notarized |
| Windows x86-64 | setup program, signed |
| Linux x86-64 | `.deb` |

- The command line program continues to be available as a separate download.
- Removing the app is documented: turn off the automatic run first. Invoices, settings and history stay.

### About window

As in the maintainer's other apps: version, links and the licenses of all libraries, readable offline. It names Papermill as the origin and the license of this repository, BSD 2-Clause. The approved look is in the [mockup](../docs/app-design.md#mockup).

## Technical approach

- The release builds the command line program first and packages it with the app. Both carry the same version and signature.
- Take over `sign-macos.sh`, `sign-windows.sh`, the license list and the installer jobs from PhotoWrench and the Access Inspector.
- Signing needs the Apple and Microsoft credentials as secrets of this repository. The maintainer sets them. The Windows installers of the other apps are not signed yet.
- The expensive builds run only for a release or on request, as before.

## Privacy and security

Only the signing steps of the release receive the credentials. The help opens links in the browser and loads nothing by itself.

## Decisions

- **No release before setup and schedule work without a terminal.** An app that still needs one would miss its purpose.
- **The app is called Invoice2mail.** Its icon is [docs/app-design/icon/icon.svg](../docs/app-design/icon/icon.svg). Icon and photo are excluded from the license of the repository, which `README.md` must say as well.
- **Signed Windows installer before promoting the app.** Otherwise Windows warns about it.

## Acceptance criteria

- Every setting, status and problem shown in the app has an explanation in both languages.
- Installing and starting works on a fresh macOS and Windows account without a warning about an unknown developer.
- An update during a scheduled run does not damage anything.
- After an update, settings, history, saved passwords and the automatic run still work.
- On a fresh account, a person without technical knowledge completes the path from download to the first automatic run.
- The list of third-party licenses is complete.

## Doc updates

`README.md` (app first, command line second), `SPEC.md`, `SECURITY.md`, `WORKFLOW.md`, `workbench.yaml`, `STATUS.md`, `CHANGELOG.md`.
