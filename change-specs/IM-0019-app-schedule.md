---
status: implemented
updated: 2027-01-02
---

# IM-0019: Automatic run and history

- **Type:** Feature
- **Previous step:** [IM-0018](IM-0018-app-setup.md)
- **Next step:** [IM-0020](IM-0020-app-release.md)

## Summary

The app sets up the daily run with a switch and a time. It shows recent runs, the last successful one, errors and runs that did not happen.

## Motivation

The README needs six manual steps with a terminal and a schedule file. Afterwards nothing but a command and a log file tells whether it works.

## Scope

Turn on, change and turn off one daily run, take over an existing manual schedule, and the area History. The automatic run is shown on the overview and set up in section 5 of the settings page. Not included: several schedules, running while the user is signed out, and deleting old entries.

## Behaviour

The sketches are in [docs/app-design.md](../docs/app-design.md#history).

### Automatic run

```text
Automatic run: On · daily at 6:00
Last successful run: today, 6:00. No new invoices.
Next run: tomorrow, 6:00
If the computer is asleep at that time, the run starts when it wakes up.
[Fetch now] [Change time] [Turn off]
```

- **The same on Linux, macOS and Windows.** The app uses the schedule of each system in the background and does not mention it.
- **Turning it on:** choose the time. During setup this is part of **Save and turn on**. The app first explains which questions the system may ask, for example about Keychain or the invoice folder, and then starts one run through the schedule. The app says beforehand that this is a real run that sends new invoices. Only if it succeeds does the app show **On**. Otherwise it shows the problem and the next step.
- **What happens when the computer is asleep, switched off or signed out** is written next to the time, in the words that apply to the system in use.
- **Existing schedule:** if a schedule for the command line program exists, such as the one from the README, the app shows it and offers to replace it. Two schedules never run side by side.
- **Another copy of the program:** the replaced schedule uses the program that comes with the app. This matters before an update changes the database, because an older copy then refuses to work. macOS may ask once for access to the saved passwords.
- **Broken schedule:** if the app was moved or the schedule was removed or disabled in the system settings, the app says so and offers to repair it.

### History

- A list of runs with date and time, automatic or manual, result, new invoices and sent mails. Details show each account, each delivery and each problem.
- The last successful run stands out.
- **Missed runs** appear in the list and on the overview: "No run yesterday. The computer was probably off or you were signed out." They are caught up by the next run. If the log shows that a run started but failed early, the app shows that reason instead.
- **Errors** start with what happened and what helps, for example "O2 wants to confirm your sign-in with an SMS code" with the button **Sign in now**.
- **Error log:** the technical log is one click away, to read, copy and show in its folder.
- The problem report by email continues to work. The app shows the address that receives it and whether the last report failed.

## Technical approach

| System | Schedule | Missed time |
|---|---|---|
| macOS | LaunchAgent in `~/Library/LaunchAgents` | catches up after sleep, not after shutdown |
| Windows | Task Scheduler, only while signed in, `StartWhenAvailable` | catches up when possible |
| Linux | systemd user timer, `Persistent=true` | catches up when possible |

- The schedule starts the bundled command line program directly, with `--unattended` and `--log-file` from [IM-0021](IM-0021-app-interface.md). The app is not involved in a scheduled run.
- The app manages the schedule itself and reads the real state from the system each time instead of remembering it.
- **Run history:** the command `runs` returns recent runs and the last successful complete run.
- **Missed runs** leave no entry. Neither does a run that cannot start or open the database. Compare the schedule since it was turned on with the saved unattended runs, allowing for a late start after sleep. Nothing is written to the history for them.
- **Log file:** the command line program writes it itself, in the same way on all systems. It also covers failures before the database opens.

## Privacy and security

- The schedule contains the path of the command line program, its arguments and the time. No logins, addresses or secrets.
- The log follows the existing rules: no secrets, portal responses or server replies.
- Another schedule is removed only after confirmation. Its file is kept as a backup outside the folder the system loads.

## Decisions

- **The operating system runs the schedule.** The app does not have to be open, and no service runs permanently.
- **A LaunchAgent file instead of an agent inside the app bundle** (`SMAppService`). An agent in the signed bundle has a fixed definition, but the user chooses the time.
- **Missed runs are derived, not recorded.** They are visible only when the app is opened, because nothing runs while the computer is off.

## Acceptance criteria

- Turning on, changing the time and turning off work without a terminal and take effect in the system.
- The app shows **On** only if the system has the schedule and a run through it succeeded.
- The manual schedule from the README is recognised and replaced without a second run per day.
- Successful, failed, interrupted and missed runs are distinguishable, as is the last successful run.
- A run after waking from sleep does not count as missed. Days before the schedule was turned on do not either.
- The log explains a run that could not open the database.
- On Windows, a scheduled run opens no console window.
- Tested in a real session on macOS and Windows. Linux is tested or listed as unverified.

## Doc updates

`SPEC.md` sections 1 and 7, `README.md` (schedule), `ARCHITECTURE.md`, `CHANGELOG.md`.
