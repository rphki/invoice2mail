---
status: proposed
updated: 2027-01-02
---

# IM-0016: Foundation of the desktop app

- **Type:** Feature
- **Previous step:** [IM-0021](IM-0021-app-interface.md)
- **Next step:** [IM-0017](IM-0017-app-overview.md)

## Summary

A desktop app for Linux, macOS and Windows becomes the remote control for the command line program. It brings that program along, starts it for every action and shows the results.

## Motivation

The command line program suits automation but shuts out most people. Copying an example configuration to a hidden folder, editing it and writing a schedule file by hand is not acceptable for them. The app takes over all of that and explains itself.

[docs/app-design.md](../docs/app-design.md) contains the agreed draft with sketches of all screens, diagrams of the flows and the approved [mockup](../docs/app-design/mockup.html) with colors, styles and texts.

These principles apply to all specs of the app, IM-0016 to IM-0020:

- **Nothing is implied.** The app shows what is set up, where files are, what happened and what happens next. Nobody needs to know what a cron job is.
- **Plain words.** Terms such as cron, `launchd`, TOML, SMTP or exit code do not appear in the normal interface. Technical details are one click away.
- **No terminal and no text editor** for any step of setup or daily use.
- **Every problem comes with the next step**, as a button where possible.

## Scope

- An app window with navigation, in German and English.
- The connection to the bundled command line program through [IM-0021](IM-0021-app-interface.md).
- A test of saved passwords and folder access on macOS.

Not included: the finished screens, which follow in the next specs, and a split of the existing code into several crates. The app is not released before setup works without a terminal.

## Behaviour

- **Navigation:** a fixed bar on the left with four areas and help. There are no tabs.

  ```text
  Overview     Is everything working? What needs attention?
  Invoices     all PDFs and whether they were sent
  History      all runs, also missed ones, and the log
  Settings     one page, also used for setup
  Help
  ```

- **Linux, macOS and Windows** look the same and offer the same functions. Only system terms differ, such as "Show in Finder" and "Show in Explorer".
- **Without a configuration** the app opens the settings page from [IM-0018](IM-0018-app-setup.md), otherwise the overview. An existing configuration of the command line program is used as it is.
- **Closing the window** ends the app. There is no permanent background service. Scheduled runs start on their own. If an action is still active, the app asks before it closes.
- **While a run is active**, also one started elsewhere, the app says so and disables actions that would collide with it.
- **Language:** follows the system, can be changed in the app.

## Technical approach

```text
app (Tauri)  -- starts -->  invoice2mail  -->  O2, Vodafone, mail server
                                 |             keyring
schedule     -- starts -->       +---------->  database, PDFs, configuration
```

| Part | Task |
|---|---|
| `src/` at the root, as today | command line program with all rules, the only access to portals, mail, keyring, database and configuration |
| `src-tauri/` | starts the command line program, passes messages on, opens dialogs and files, manages the schedule |
| `app/` | interface in React and TypeScript |

- **Thin app:** it displays, asks and starts. It makes no decisions about invoices or mail and never reads the database or the configuration file itself.
- **Bundled program:** Tauri packages the command line program as an external binary and signs it with the app. The app always uses this copy, never one from the `PATH`, and checks the interface version at the start. The executable of the app needs a different name, because macOS and Windows ignore upper and lower case.
- **Model:** the AI Agent Access Inspector, for one permission per Tauri command, a strict content security policy and translations in German and English. The interface cannot start arbitrary programs or arguments.
- **After an update** the app runs `update-database` first, because reports reject a database with older migrations.
- **Other copies:** a newer app may update the database, after which an older command line program refuses to work. The app therefore warns if a schedule still uses another copy, see [IM-0019](IM-0019-app-schedule.md).
- **The Cargo workspace** gets `src-tauri` as a second member. `cargo build` at the root still builds only the command line program.

## Privacy and security

- All secrets stay in the system keyring, and only the command line program reads them. An entered password or SMS code goes through the app to that program and is not kept.
- The app itself makes no network requests. No tracking.

## Decisions

- **Remote control instead of a shared core.** The command line program is in daily use and stays as it is. Window and schedule use the same program, so macOS has only one program to trust with the saved passwords.
- **Few areas, no tabs.** Whether an invoice was sent belongs to the invoice, so there is no separate outbox. The automatic run is on the overview and in the settings.
- **The command line program remains available on its own** for automation.
- **React,** because the Access Inspector provides the closest working model.

## Acceptance criteria

- Apart from the additions in IM-0021, the command line program is unchanged.
- Signed test builds on a Mac show: a password saved through the app can be read by a scheduled run without a question, also after an update to a newer build. Access to an invoice folder in Google Drive works for both.
- The switch from the existing unsigned copy to the bundled one is tested, and the questions macOS asks are documented. If the tests fail, settle the approach before continuing.
- No console window appears on Windows when the app starts the command line program.
- A crash or a forced end of the app leaves no damaged state.
- The app opens with an existing configuration and database and changes neither, apart from pending migrations.

## Doc updates

`SPEC.md` section 1, `ARCHITECTURE.md`, `AGENTS.md` and `WORKFLOW.md` (frontend checks), `workbench.yaml`, `CHANGELOG.md`.
