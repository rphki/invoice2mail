---
status: proposed
updated: 2027-01-01
---

# IM-0016: Foundation of the desktop app

- **Type:** Feature
- **Previous step:** [IM-0015](IM-0015-discard-deliveries.md)
- **Next step:** [IM-0017](IM-0017-app-overview.md)

## Summary

A desktop app for Linux, macOS and Windows joins the command line program. Both use the same Rust core, the same configuration, the same database and the same saved passwords.

## Motivation

The command line program suits automation but shuts out most people. Copying an example configuration to a hidden folder, editing it and writing a schedule file by hand is not acceptable for them. The app takes over all of that and explains itself.

These principles apply to all specs of the app, IM-0016 to IM-0020:

- **Nothing is implied.** The app shows what is set up, where files are, what happened and what happens next. Nobody needs to know what a cron job is.
- **Plain words.** Terms such as cron, `launchd`, TOML, SMTP or exit code do not appear in the normal interface. Technical details are one click away.
- **No terminal and no text editor** for any step of setup or daily use.
- **Every problem comes with the next step**, as a button where possible.

## Scope

- Split the code into a core without Tauri, the command line program and the app.
- An app window with navigation, German and English, and a connection to the core.
- An unattended mode of the app for the schedule in [IM-0019](IM-0019-app-schedule.md).
- A test of saved passwords across app, schedule and updates on macOS.

Not included: the finished screens, which follow in the next specs. The app is not released before setup works without a terminal.

## Behaviour

- **Navigation:** Overview, Invoices, Outbox, Automatic run, Activity, Settings, Help.
- **Without a configuration** the app starts with the setup from [IM-0018](IM-0018-app-setup.md). An existing configuration of the command line program is used as it is.
- **Closing the window** ends the app. There is no permanent background service. Scheduled runs start on their own.
- **While a run is active**, also one started elsewhere, the app says so and disables actions that would collide with it.
- **Language:** follows the system, can be changed in the app.

## Technical approach

```text
crates/core     all logic, no Tauri, no terminal
crates/cli      arguments, terminal prompts, printed results
src-tauri       thin layer: commands, dialogs, unattended mode
src             interface in React and TypeScript
```

- **Model:** the AI Agent Access Inspector, which has the same split, one permission per Tauri command, a strict content security policy and translations in German and English.
- **Questions:** the app implements `Prompt` from [IM-0012](IM-0012-prompt-interface.md) with dialogs for password, SMS code and confirmation. A dialog can be cancelled, which ends the operation cleanly.
- **Progress and results:** the app receives the updates and results from [IM-0013](IM-0013-structured-results.md) and never parses text output.
- **Unattended mode:** the schedule starts the executable of the app itself with an argument. It then runs without a window, passes no `Prompt` and behaves like an unattended `invoice2mail run`.
- **Cancelling:** `src/shutdown.rs` holds one flag for the whole process. The app stays open after a run, so each run needs its own.
- **Keyring calls** must not freeze the window while the system shows its own dialog.
- **After an update** the read-only access rejects a database with older migrations. The app applies pending migrations at the start, under the writer lock.

## Privacy and security

- All secrets stay in the system keyring. The interface passes an entered password or SMS code to the core and never receives a saved one.
- The app contacts only the chosen portals and the user's mail server. No tracking.

## Decisions

- **Shared core instead of calling the command line program.** No text parsing, and both always behave the same.
- **One executable for the window and the schedule.** macOS ties Keychain access to the program. A second program reading the same password may trigger a question that nobody answers at 6:00.
- **The command line program stays** for automation and uses the same files.
- **React,** because the Access Inspector provides the closest working model.

## Acceptance criteria

- The command line program behaves as before. Its tests pass after the split.
- The core builds without Tauri and without terminal libraries.
- Signed test builds on a Mac show that a password saved in the window can be read without a question by the unattended mode, also after an update to a newer build. The result for the separate command line program is documented. If the test fails, settle the approach before continuing.
- The unattended mode shows no window, no Dock icon and, on Windows, no console.
- The app opens with an existing configuration and database and changes neither, apart from pending migrations.

## Doc updates

`SPEC.md` section 1, `ARCHITECTURE.md`, `AGENTS.md` and `WORKFLOW.md` (frontend checks), `workbench.yaml`, `CHANGELOG.md`.
