# invoice2mail

**Get your invoices delivered by email, even when your provider doesn't support it.**

invoice2mail downloads O2 and Vodafone invoices (Germany), archives the original PDFs on your computer and emails a copy to an address you choose. It is a command line program for Linux, macOS and Windows and a fork of [Papermill](https://github.com/DASPRiD/papermill).

**There is no release yet.** Automated tests use simulated portals and a local mail server. O2 and mail delivery also work with a real account on macOS. Vodafone, scheduled runs and real use on Windows and Linux still need to be verified, see [the acceptance record](change-specs/IM-0011-finalize-invoice2mail.md).

## Install

Install Rust from [rustup](https://rustup.rs) and build the program:

```sh
cargo build --locked --release
```

Copy `target/release/invoice2mail` (`invoice2mail.exe` on Windows) to a permanent place, for example `~/.local/bin`. The scheduled job should use the same file as your manual runs, because the keyring may ask again for a different program.

You need a desktop session with an unlocked keyring: Keychain on macOS, Credential Manager on Windows or a Secret Service such as GNOME Keyring on Linux. Servers without a desktop are not supported.

## Configure

Save a copy of [config.example.toml](config.example.toml) under the default path and replace the invented values.

| Platform | Configuration | Database |
|---|---|---|
| Linux | `~/.config/invoice2mail/config.toml` | `~/.local/share/invoice2mail/state.db` |
| macOS | `~/Library/Application Support/invoice2mail/config.toml` | `~/Library/Application Support/invoice2mail/state.db` |
| Windows | `%APPDATA%\invoice2mail\config.toml` | `%LOCALAPPDATA%\invoice2mail\state.db` |

Linux respects the XDG settings. `--config PATH` selects another file. In that case, also set the top-level `state` key to keep its database separate. Relative paths start at the configuration file's directory.

- **`since`** is the first issue date to process. Choose the first invoice you have not handled yet. Moving it back later can trigger more downloads and emails.
- **`archive.directory`** must be a new, empty folder on a local disk that supports hard links. Avoid folders synchronized by a cloud service. On macOS, scheduled programs may not reach `~/Documents`.
- **`name`** identifies an account permanently. Renaming it can cause duplicate downloads and emails.
- **`send_mail = false`** keeps an account's invoices local. If you never send mail, leave out the whole `[mail]` section.
- **`notify`** receives a message when an unattended run fails. It defaults to `from` and must differ from `to`.

Passwords do not belong in this file. The program asks for them and stores them in the keyring.

## First run

Run these commands in a terminal, one after the other:

```sh
invoice2mail download --dry-run   # signs in and lists new invoices, stores nothing
invoice2mail download             # archives the PDFs and queues the mail
invoice2mail outbox               # shows what would be sent, and to whom
invoice2mail test-mail            # sends a message without an invoice
invoice2mail send                 # sends the queued invoices
invoice2mail status --list        # lists every invoice and its state
```

O2 may ask for an SMS code. Before the first `send`, check that the recipient accepts your sender address, PDF attachments and the message size. A successful `send` or `test-mail` means that your SMTP server accepted the message. It does not prove that it arrived or was imported.

Sign-in to the mail server uses a username and password over verified TLS. Some providers need an app password. Providers that require OAuth are not supported. A message may have at most 20 MB, or less if the server says so.

## Commands

| Command | What it does |
|---|---|
| `invoice2mail` or `run` | downloads new invoices, then sends everything that is queued |
| `download` | downloads and queues, sends nothing |
| `send` | sends the queue without contacting O2 or Vodafone |
| `status`, `status --list` | totals per account and the latest run, or every invoice |
| `outbox` | pending and uncertain deliveries with the last error |
| `resolve ID --sent` or `--retry` | decides an uncertain delivery |
| `resend ID` | sends a delivered invoice again, after confirmation or with `--yes` |
| `test-mail` | sends a test message to the configured recipient |

`--account NAME` limits `run`, `download`, `send`, `status` and `outbox` to one account. `--dry-run` previews `run`, `download` and `send`.

Exit codes: 0 for success, 1 for errors or unresolved deliveries, 2 for invalid arguments or configuration. Treat the output as private.

## When something goes wrong

- **Pending:** the invoice was definitely not sent. `outbox` shows the reason. Fix it and run `invoice2mail send`.
- **Uncertain:** the connection ended before the server confirmed the message, or an archived PDF had no database record. invoice2mail never repeats such a delivery by itself. Look in the recipient's inbox first:

  ```sh
  invoice2mail outbox
  invoice2mail resolve 42 --sent    # it arrived
  invoice2mail resolve 42 --retry   # it did not, queue it again
  invoice2mail send
  ```

- **Blocked:** if an account was removed, its mail was disabled, the recipient changed or the PDF was changed, the delivery stays queued. Restore the setting or the file to release it. Queued invoices are never redirected.
- **Discard blocked mail:** if an account was removed, its mail was disabled or the recipient changed, the next `run` or `send` in a terminal asks whether to discard the waiting mail. With no, nothing changes and the command stops. With yes, the PDFs stay in the archive, but this mail is never sent. Scheduled runs never discard anything.
- **Password rejected or SMS required:** run `invoice2mail download --account NAME` in a terminal. For the mail password, use `invoice2mail send` or `test-mail`.
- **Keyring locked:** unlock it in your desktop session. Unattended runs give up after 30 seconds.
- **Missing PDF:** restore it from a backup. Never delete the database to force another download.

## Schedule it

Schedule a daily run once the interactive run works. Use your own desktop session, not a system service. These examples have not been tested in a real session yet. Replace the paths with your own.

**macOS**, `~/Library/LaunchAgents/invoice2mail.plist`, activated with `launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/invoice2mail.plist`:

```xml
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>invoice2mail</string>
  <key>ProgramArguments</key>
  <array><string>/Users/you/.local/bin/invoice2mail</string></array>
  <key>StartCalendarInterval</key>
  <dict><key>Hour</key><integer>9</integer><key>Minute</key><integer>0</integer></dict>
  <key>Umask</key><integer>63</integer>
  <key>StandardOutPath</key><string>/Users/you/Library/Logs/invoice2mail.log</string>
  <key>StandardErrorPath</key><string>/Users/you/Library/Logs/invoice2mail.log</string>
</dict>
</plist>
```

If Keychain asks for access during the first scheduled run, choose *Always Allow*. The program is not signed, so a new version can trigger the question again.

**Linux**, activated with `systemctl --user enable --now invoice2mail.timer`. `journalctl --user -u invoice2mail` shows the output.

```ini
# ~/.config/systemd/user/invoice2mail.service
[Service]
Type=oneshot
ExecStart=%h/.local/bin/invoice2mail

# ~/.config/systemd/user/invoice2mail.timer
[Timer]
OnCalendar=*-*-* 09:00
Persistent=true

[Install]
WantedBy=timers.target
```

**Windows**, in PowerShell. The task runs only while you are logged on. Keep `< NUL`. Without it, the task window counts as a terminal: the program waits for input there and sends no failure message.

```powershell
$action = New-ScheduledTaskAction -Execute cmd.exe -Argument '/c ""C:\Tools\invoice2mail.exe" < NUL"'
$trigger = New-ScheduledTaskTrigger -Daily -At 9am
$settings = New-ScheduledTaskSettingsSet -StartWhenAvailable
Register-ScheduledTask -TaskName invoice2mail -Action $action -Trigger $trigger -Settings $settings
```

`invoice2mail status` shows when the latest run started and how it ended. If an unattended run fails, you get one email per run until the problem is solved. If mail itself is the problem, only the exit code and the log show it.

## Backup

Back up the configuration, the archive and the database together while invoice2mail is not running. Include `state.db-wal` if it exists. Passwords stay in the keyring and are not part of the backup.

An older database does not know what was sent after the backup. Invoices whose PDFs are still in the archive become uncertain. If the PDFs are missing too, they are downloaded and **sent again**. If the database is missing but the archive is not empty, the program stops instead of guessing.

## Coming from Papermill

There is no migration. Use a new database and a new archive, and set `since` to the first invoice you still need. Papermill's configuration, database and keyring entries are not touched.

## More

[Architecture](ARCHITECTURE.md) · [Specification](SPEC.md) · [Development](WORKFLOW.md) · [Security](SECURITY.md) · [Changes](CHANGELOG.md)

Licensed under the [BSD 2-Clause License](LICENSE).
