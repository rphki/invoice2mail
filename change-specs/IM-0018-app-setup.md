---
status: proposed
updated: 2027-01-02
---

# IM-0018: Guided setup

- **Type:** Feature
- **Previous step:** [IM-0017](IM-0017-app-overview.md)
- **Next step:** [IM-0019](IM-0019-app-schedule.md)

## Summary

The app leads through the complete setup step by step, tests each step right away and allows a trial that can be discarded and repeated.

## Motivation

Setup currently means copying `config.example.toml` to a hidden folder, editing it and running commands in the right order. Users never need to see that file.

## Scope

- Setup from the first start to a successful trial, and changing every setting later.
- Saving the settings, a trial separate from real data, and a reset.

Not included: new providers, mail sign-in with OAuth, several recipients, moving an archive that already contains invoices.

## Behaviour

Each step explains in one or two sentences what is needed and why. Users can go back, and an interrupted setup continues where it stopped.

1. **Provider.** Choose O2 or Vodafone, enter login and password, and an SMS code if O2 asks for one. The app signs in immediately and shows whether it worked. Further accounts can be added.
2. **Start date.** A date picker for the first invoice to fetch. Next to it, the app lists the invoices this would include, before anything is downloaded.
3. **Folder.** The system's folder dialog. If Google Drive is installed, the app suggests a folder there, with the hint that the PDFs are then available on all devices and are uploaded to Google. Any other folder is possible.
4. **Mail.** Choose whether invoices are mailed or only saved, per account. Enter mailbox, password and recipient. For common providers the app fills in the server and explains where to create an app password. **Test connection** signs in. **Send test message** then sends a message without an invoice, to the user's own address by default or to the recipient.
5. **Trial.** Download invoices, look at them, send them to oneself. See below.
6. **Automatic run.** Turn it on and choose the time, see [IM-0019](IM-0019-app-schedule.md). Afterwards the overview opens.

Before the first real delivery the app shows which invoices would go to which recipient and asks for confirmation.

### Trial

- Uses its own folder and its own database. Mail goes only to the user's own address, never to the configured recipient.
- **Discard and try again** removes only what the trial created. This can be repeated as often as needed.
- Real data stays untouched, so a trial can never cause duplicate mail to an accountant.
- Saved passwords and the O2 device credential are shared with the real setup, so that a trial does not request another SMS each time.

### Reset

Two separate actions in the settings:

- **Go through setup again:** keeps invoices, history and passwords.
- **Start from scratch:** for a genuine new beginning. The app warns clearly that it forgets what was already sent and that old invoices could reach the recipient **a second time**, and says how many were sent so far. The PDFs stay. The old database is kept as a backup, a new empty folder is chosen, and the automatic run is turned off until the setup is complete again. Removing the saved passwords is a separate choice.

### Later changes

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
- **A separate trial instead of deleting real history.** The history is the protection against duplicate mail.

## Acceptance criteria

- A person without technical knowledge gets from installation to a successful trial without terminal, text editor or documentation.
- Every step shows success or a comprehensible error before the next one.
- Discarding a trial leaves no file, database or waiting mail of the trial, and changes no real data.
- No trial message reaches the configured recipient.
- The written file works with the command line program. Comments stay. A failed write leaves the old file in place.
- The app rejects a folder without hard links and accepts a tested Google Drive folder on macOS, also for an unattended run.
- Start from scratch sends nothing before a new confirmation.

## Open questions

- **One address for everything:** the configuration rejects a recipient that equals the address for problem reports, which defaults to the sender. Somebody who sends invoices to their own mailbox would need a second address. The trial needs this too, because it sends to the user's own address. Recommendation: allow equal addresses if the user confirms in the app that it is a personal mailbox and not an automated inbox. To be decided before this spec is implemented.
- **Google Drive without local copies:** if Drive keeps files only online, sending or checking an older PDF may need a connection. To be tested before the suggestion is offered.

## Doc updates

`SPEC.md` sections 1, 2 and 7 (setup, writing the configuration, synchronized folders), `README.md`, `ARCHITECTURE.md`, `CHANGELOG.md`.
