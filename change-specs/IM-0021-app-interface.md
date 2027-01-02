---
status: implemented
updated: 2027-01-02
---

# IM-0021: Interface for the desktop app

- **Type:** Feature
- **Previous step:** [IM-0015](IM-0015-discard-deliveries.md)
- **Next step:** [IM-0016](IM-0016-app-foundation.md)

## Progress

Implemented in small steps, each with its own pull request:

- [x] Mail addresses may be equal
- [x] `--json` with results and progress, see [the messages](../docs/app-interface.md)
- [x] Stable codes for problems, blocked deliveries and errors. Still open: the saved `last_error` of an invoice has only a text, a code there needs a migration
- [x] Questions, answers and cancelling over standard input
- [x] `check` and `runs`
- [x] `--unattended` and `--log-file`. Not yet tried in the Windows Task Scheduler
- [x] `settings show` and `settings save`
- [x] `forget`, `reset` and `update-database`

## Summary

The command line program gets a JSON mode and a few commands, so that the desktop app can control it like a remote control. Existing commands, their output and existing schedules stay the same.

## Motivation

The command line program works and runs daily. The app should use it as it is instead of rebuilding it. Two things are missing for that: the output is text for people, and without a terminal every run counts as unattended, so an app could enter neither a password nor an SMS code.

## Scope

- `--json` for all commands, with results, progress and questions
- New commands for connection tests, recent runs and settings
- Explicit options for scheduled runs

Not included: the app, a network interface, a permanently running process, and setting up the schedule.

## Behaviour

Without the new options nothing changes, except that the configuration accepts equal mail addresses.

### `--json`

Each command is one process that ends with its result. Standard output carries one JSON object per line, standard input carries the answers.

| Message | Content |
|---|---|
| start | version of the program and of the interface |
| update | progress, as in `results.rs` |
| question | number, kind (portal password, SMS code, mail password, confirmation), account, whether the previous answer was rejected |
| answer (input) | number of the question and the answer, or that the user cancelled |
| cancel (input) | finish the current invoice and stop, like the first Ctrl+C |
| result | result of the command, or an error with a stable code and an English text |

- `--json` means that somebody is present and answers questions. A run with it counts as attended and sends no failure notification.
- If the app disappears, standard input ends. The program then finishes the current invoice and stops. An open question counts as cancelled.
- Exit codes stay the same. Diagnostics go to standard error.

### New commands

| Command | What it does |
|---|---|
| `check account NAME` | signs in, saves a verified password as before and returns the available invoices with date and number. Downloads nothing |
| `check mail` | signs in to the mail server, sends nothing |
| `check folder PATH` | tests whether PDFs can be stored there reliably |
| `runs` | recent runs and the last successful complete run |
| `settings show` | settings, paths of the configuration, archive and database, version |
| `settings save` | validates changed values and writes the configuration. Asks about waiting mail first if the change would block it, as in [IM-0015](IM-0015-discard-deliveries.md) |
| `forget account NAME` or `forget mail` | removes saved passwords after confirmation |
| `reset` | moves the database aside as a backup after confirmation. PDFs stay |
| `reset --trial` | deletes the database and the PDFs recorded in it. Works only with a configuration marked as a trial |
| `update-database` | applies pending migrations under the writer lock |

`check account`, `check mail` and `check folder` also accept unfinished settings on standard input, because setup tests each section before the configuration is complete.

### Mail addresses

The validation no longer rejects a `notify` address that equals `to`. Sender, recipient and the address for problem reports can be chosen freely.

### Scheduled runs

- `--unattended` states explicitly that nobody can answer. Without it, the missing terminal decides as before. It replaces the workaround `< NUL` on Windows.
- `--log-file PATH` writes the log with a limited size, readable only for the current user. It also covers failures before the database opens.

## Technical approach

- A third implementation of `Prompt` from [IM-0012](IM-0012-prompt-interface.md) writes questions and waits for answers. A second output next to `console.rs` writes the results from [IM-0013](IM-0013-structured-results.md). The workflow itself does not change.
- Reports such as `Overview` and the rows of the outbox get a JSON form of their own, so that a change of the database does not silently change the interface.
- **Stable codes:** problems and blocked deliveries get a code in addition to the text, also in the saved runs. The app translates them and offers the matching button. Older entries without a code show their text.
- **`settings save`** changes only the affected values, keeps comments, checks the result with the existing validation and replaces the file atomically. If the file changed since `settings show`, it refuses. All other commands still never write the configuration.
- **Runs:** the database can only return the latest run today. Add queries for a list and for the last successful `run` without an account filter.
- **Interface version:** additions keep the version, incompatible changes raise it.

## Privacy and security

- Passwords and SMS codes arrive only through standard input. They never appear in arguments, environment variables, output, logs or errors.
- The program never returns a saved secret, only whether one is needed.
- No port is opened. Only the process that started the program can talk to it.

## Decisions

- **Child process with JSON instead of a shared library.** The working program stays untouched, only one program accesses the keyring and the database, and a crash of the app does not affect a scheduled run. Backup programs such as Borg offer their interfaces to other programs the same way.
- **One process per command instead of a service.** Nothing runs permanently, and there is no state to keep in step.
- **Settings are checked and written by the command line program,** so that there is one set of rules.

## Acceptance criteria

- Output, exit codes and prompts of the existing commands are unchanged. Their tests pass without changes to the expected results.
- A test program completes a sign-in with password, rejected password and SMS code, a confirmation, a cancellation and an unexpected end of input.
- Secrets used in the tests appear in no output, log or error.
- `settings save` keeps comments, rejects invalid values without touching the file and detects a change made elsewhere.
- `reset --trial` refuses a normal configuration and deletes no file that the trial did not create.
- One address works as sender, recipient and `notify`. Existing configurations behave as before.
- Checks and previews send no mail and change no invoice.
- The JSON messages are documented and covered by examples that the app's tests use as well.
- On Windows, `--unattended` works in Task Scheduler without `cmd.exe` and `< NUL`.

## Doc updates

`SPEC.md` sections 1 to 3, 6 and 8, `README.md` (new commands, Windows schedule), `ARCHITECTURE.md`, `CHANGELOG.md`, and a description of the messages in `docs/`.
