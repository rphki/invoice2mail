---
status: proposed
updated: 2027-01-02
---

# IM-0018: Setup and settings on one page

- **Type:** Feature
- **Previous step:** [IM-0017](IM-0017-app-overview.md)
- **Next step:** [IM-0019](IM-0019-app-schedule.md)

## Summary

The complete setup is one page that is filled in from top to bottom. It checks every entry right away and allows a trial that can be discarded and repeated. The same page later serves as the settings.

## Motivation

Setup currently means copying `config.example.toml` to a hidden folder, editing it and running commands in the right order. Users never need to see that file.

## Scope

- Setup from the first start to a successful trial, and changing every setting later.
- Saving the settings, a trial separate from real data, and a reset.

Not included: new providers, mail sign-in with OAuth, several recipients, moving an archive that already contains invoices.

## Behaviour

The sketches are in [docs/app-design.md](../docs/app-design.md#setup-and-settings-one-page).

The page has five sections below each other and a bar at the bottom that stays visible. Each section explains in one or two sentences what is needed and why. Whether an entry works is shown next to it.

```text
> 1  Account        ok  O2, name@example.com
> 2  Start date     ok  from 2026-11-01, 2 invoices
v 3  Folder
     Where should the PDFs go?
     [ Google Drive / Invoices ]  [ Choose ]
     ok  Saving works
     Tip: in Google Drive you have them everywhere.
> 4  Mail           still open
> 5  Automatic run  still open
-----------------------------------------------------
[ Trial ]                     [ Save and turn on ]
```

### Sections open and close

- The section the user is working on is open. A finished section shrinks to one line with the most important information, for example "2 invoices". Opening it shows the details, for example which invoices.
- A section closes when it is finished **and** the user continues in another one, so that nothing disappears while reading. It can also be closed by hand.
- Several sections may be open, and the order is free. A section with a problem never closes by itself.
- The page scrolls if it does not fit. If something is missing, the bar at the bottom names it and leads there.

### The five sections

1. **Account.** Choose O2 or Vodafone, enter login and password and sign in. If O2 asks for an SMS code, the field appears directly below the password. The app shows whether it worked and how many invoices it found. Further accounts can be added.
2. **Start date.** A date picker for the first invoice to fetch. Below it, the app lists which invoices are included and which are before the date, without downloading anything.
3. **Folder.** The system's folder dialog. If Google Drive is installed, the app suggests a folder there, with the hint that the PDFs are then available everywhere and are uploaded to Google. Any other folder is possible.
4. **Mail.** A switch decides whether invoices are mailed or only saved. If it is off, the fields disappear. Otherwise enter recipient, mailbox and password. **Test connection** signs in. **Send test message** sends a message without an invoice, to the user's own address by default or to the recipient. For common providers the app fills in the server and explains where to create an app password.
5. **Automatic run.** A switch and a time, see [IM-0019](IM-0019-app-schedule.md).

Rarely needed fields are hidden behind "More": own mail server, another address for problem reports, mailing and start date per account.

**Save and turn on** asks once before the first real delivery: how many invoices go to which recipient, and when the automatic run starts. Afterwards the overview opens. If the app is closed before that, it keeps the entries except passwords.

### Trial

- Uses the current entries of the page and shows the result on the same page, above the buttons: sign-in, downloaded invoices with a button to view them, sent messages. It is optional.
- Uses its own folder and its own database. Mail goes only to the user's own address, never to the configured recipient.
- **Discard and try again** removes only what the trial created. This can be repeated as often as needed.
- Real data stays untouched, so a trial can never cause duplicate mail to an accountant.
- Saved passwords and the O2 device credential are shared with the real setup, so that a trial does not request another SMS each time.

### Reset

Setup can be changed at any time by opening a section, which keeps invoices, history and passwords.

**Start from scratch** at the bottom of the page is for a genuine new beginning. The app warns clearly that it forgets what was already sent and that old invoices could reach the recipient **a second time**, and says how many were sent so far. The PDFs stay. The old database is kept as a backup, a new empty folder is chosen, and the automatic run is turned off until the setup is complete again. Removing the saved passwords is a separate choice.

### Later changes

- The settings open with all sections closed, so that the whole setup is visible at a glance. The button is then called **Save changes**.
- Below the sections, the page shows where settings, database and log are, each with a button that shows it in the file manager.
- An earlier start date shows the additional invoices and mails before it is saved.
- The name of an account is set once and then fixed, because renaming it causes duplicate downloads and mails.
- Before an account is removed, its mail is switched off or the recipient changes, the app asks about waiting mail as in [IM-0015](IM-0015-discard-deliveries.md). Here, cancelling keeps the setting.

## Technical approach

- **`config.toml` remains the only source of settings** for the app and the command line program. The app passes new values to `settings save` from [IM-0021](IM-0021-app-interface.md), which checks and writes them. If the file was changed elsewhere in the meantime, the app reloads and shows the difference.
- **Sign-in during setup** uses `check account` and `check mail` with the unfinished settings. Passwords are saved only after a successful sign-in. `check account` also returns the available invoices, so the start date needs no second sign-in.
- **Folder check:** `check folder` creates, syncs, hard links, reads and removes a test file, because the archive publishes PDFs through hard links. It also checks that the folder is empty. If the check fails, explain why and ask for another folder.
- **The database always stays in the local application folder.** Warn if `state` points to a synchronized folder, because synchronization can damage it.
- **The trial is the same program with a second configuration file** (`--config`) that is marked as a trial and names the trial folder, the trial database and the user's own address. Equal account names and logins lead to the same saved passwords.
- **Discarding the trial** uses `reset --trial`, starting from scratch uses `reset` and, if chosen, `forget`. One archive still belongs to exactly one database.

## Privacy and security

- Passwords go to the keyring only, never into the configuration, the log or the trial data.
- Invoices in a synchronized folder are stored at the cloud provider. The app says so at the choice of the folder.

## Decisions

- **Synchronized folders are allowed for PDFs** after a successful check, which replaces the current advice against them. The maintainer uses Google Drive this way.
- **All addresses are free to choose.** Sender, recipient and the address for problem reports may be the same, without a confirmation. If problem reports go to the same address as invoices, the app only mentions it, because an automated inbox might not show them to anyone.
- **One page instead of a sequence of screens.** A screen for a single date or folder is tedious, and one page shows everything at once.
- **Setup and settings are the same page,** so there is only one place to know.
- **A separate trial instead of deleting real history.** The history is the protection against duplicate mail.

## Acceptance criteria

- A person without technical knowledge gets from installation to a successful trial without terminal, text editor or documentation.
- All sections are on one page. Every section shows success or a comprehensible error.
- A closed section shows its result in one line, and one with an error stays open.
- Discarding a trial leaves no file, database or waiting mail of the trial, and changes no real data.
- No trial message reaches the configured recipient.
- The written file works with the command line program. Comments stay. A failed write leaves the old file in place.
- The app rejects a folder without hard links and accepts a tested Google Drive folder on macOS, also for an unattended run.
- Start from scratch sends nothing before a new confirmation.

## Open questions

- **Google Drive without local copies:** if Drive keeps files only online, sending or checking an older PDF may need a connection. To be tested before the suggestion is offered.

## Doc updates

`SPEC.md` sections 1, 2 and 7 (setup, writing the configuration, synchronized folders), `README.md`, `ARCHITECTURE.md`, `CHANGELOG.md`.
