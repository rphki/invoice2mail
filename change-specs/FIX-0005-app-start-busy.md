---
status: implemented
updated: 2027-01-02
---

# FIX-0005: Start the desktop app without a busy failure

- **Type:** Fix

## Summary

Opening the desktop app no longer shows "Das hat nicht geklappt." at the bottom. The overview loads when a configuration already exists.

## Motivation

On start, the app asked the bundled command line program for settings, status and history. Several of those requests ran at the same time. The program accepts only one command at a time, so the later requests failed with `busy`. The window then showed a generic failure instead of the overview.

## Cause

`refresh` in `app/src/App.tsx` starts `status`, `status --list` and `runs` with `Promise.all`. `cli_start` rejects a second command while one is running. In development, React Strict Mode also starts `refresh` twice. The catch path shows `t.checkFailed` when the rejection is a string, which is how Tauri reports `busy`.

## Scope

Run commands of the bundled program one after another in the interface. Show a string rejection as the toast text. Leave the command line program, the one-at-a-time rule in `src-tauri` and the screens unchanged.

## Acceptance criteria

- Two overlapping interface commands wait for each other instead of failing with `busy`.
- Starting the app with an existing configuration loads the overview without the generic failure toast.
- A string error from Tauri appears in the toast.
- Local checks for the app pass.

## Local verification

`scripts/checks.sh` passed: format, Clippy, tests, frontend lint, frontend tests, frontend build, app Clippy, app tests and `npm audit`. The running app was not started in this session.

## Doc updates

Record the start failure in `CHANGELOG.md`. Note in `ARCHITECTURE.md` that the app runs one command of the bundled program at a time.
