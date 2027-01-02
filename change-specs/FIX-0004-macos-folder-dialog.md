---
status: implemented
updated: 2027-01-02
---

# FIX-0004: Keep the macOS folder dialog from hanging the app

- **Type:** Fix

## Summary

Choosing the invoice folder in the desktop app no longer freezes the window on macOS. The system folder dialog opens, and the app stays responsive until the user picks a folder or cancels.

## Motivation

On a Mac, opening the folder dialog to save PDFs hung the app at once. macOS reported a hang of about 20 seconds. Setup cannot continue without a working folder picker.

## Cause

`pick_folder` is a synchronous Tauri command, so it runs on the main thread. It calls `blocking_pick_folder`, which waits for the native dialog. On macOS that dialog needs the same main thread to show and to return a result. The main thread then waits on a channel while a worker thread waits for the dialog. The plugin documents that the blocking dialog APIs must not run on the main thread.

## Scope

Make `pick_folder` an async command so Tauri runs it off the main thread. Keep `blocking_pick_folder` and the existing return value. Leave the other commands, the frontend invoke and the dialog plugin unchanged.

## Acceptance criteria

- `pick_folder` is an async Tauri command.
- On macOS the folder dialog opens without hanging the window. Choosing a folder or cancelling returns to the setup page as before.
- Local checks for the app pass.

## Local verification

`scripts/checks.sh` passed: format, Clippy, tests, frontend lint, frontend tests, frontend build, app Clippy, app tests and `npm audit`. The folder dialog itself was not opened in this session.

## Doc updates

Record the hang in `CHANGELOG.md`.
