# Desktop app: agreed screens and flows

Design draft as agreed with the maintainer on 2027-01-02. It records structure and flow, not the final look. All data in the sketches is invented.

**The mockup shows the approved look.** [app-design/mockup.html](app-design/mockup.html) is plain HTML with CSS. Open the file in a browser to click through it, its first lines explain the parameters for single states. The maintainer approved it on 2027-01-02, together with the icon and the About window. Where the sketches below differ from the mockup, the mockup applies.

The change specs [IM-0016](../change-specs/IM-0016-app-foundation.md) to [IM-0020](../change-specs/IM-0020-app-release.md) describe the behaviour in detail. If they differ from this draft, the specs apply. The sketches show the German interface, because it was agreed in German. The app itself is available in German and English.

| In the sketches | In the change specs |
|---|---|
| Übersicht | Overview |
| Rechnungen | Invoices |
| Verlauf | History |
| Einstellungen | Settings |
| Hilfe | Help |
| Probelauf | Trial |
| Speichern und einschalten | Save and turn on |
| Jetzt abrufen, Vorschau | Fetch now, Preview |
| Ist angekommen, Nochmal senden | It arrived, Send again |

## Mockup

| | |
|---|---|
| ![Overview](app-design/screens/overview.webp) | ![Overview, connection broke while sending](app-design/screens/overview-connection.webp) |
| ![Invoices](app-design/screens/invoices.webp) | ![Invoice after the connection broke](app-design/screens/invoices-connection.webp) |
| ![Setup, working on the folder](app-design/screens/setup.webp) | ![Setup, result of the trial](app-design/screens/setup-trial.webp) |
| ![Settings](app-design/screens/settings.webp) | ![History](app-design/screens/history.webp) |
| ![About window](app-design/screens/about.webp) | ![Dark appearance](app-design/screens/invoices-connection-dark.webp) |

More states are in [app-design/screens/](app-design/screens/).

### What to take over

- **From the mockup:** the colors (the variables `--bg`, `--pri` and so on in the function `renderVals`, light and dark), the distances and styles in `<style>`, the structure of the screens, the line icons and the German texts.
- **Not from the mockup:** its logic. It only plays the flows with invented data. In the app, the results come from the command line program, see [IM-0021](../change-specs/IM-0021-app-interface.md).
- **Font:** the system font, as in the Access Inspector. The mockup prefers Inter if it is installed, the pictures use it.

### Design decisions

- **Blue is for buttons, orange only for what needs attention.** The maintainer's other apps use orange buttons. Here the broken connection must stand out.
- **The overview shows the path of the invoices:** fetched from, saved in, sent to.
- **Details stand to the right of the list** in the invoices and the history, not below it as in the sketches.
- **A button "Weiter"** closes a finished section of the setup and opens the next one, so that nothing moves while the user is still reading.
- **Icon:** an orange invoice in a grey envelope, [app-design/icon/icon.svg](app-design/icon/icon.svg), in the style of PhotoWrench and the Access Inspector. Create the other sizes from it with `tauri icon`.
- **About window:** as in the other apps, opened from the app menu on macOS and the Help menu on Windows and Linux. No close button, Esc or a click beside it closes it. Unlike the other apps it names BSD 2-Clause and Papermill.

Icon and photo are not covered by the license of this repository, see [icon/LICENSE](app-design/icon/LICENSE) and [photo/LICENSE](app-design/photo/LICENSE).

## Basic idea

The app is one window with four areas and help. **Setup is a single page** that is filled in from top to bottom. The same page is later called "Einstellungen". The first start opens this page, later starts open the overview. In daily use the overview is enough, because invoices are fetched automatically.

```mermaid
flowchart TD
  A[Open the app] --> B{Already set up?}
  B -->|no| C[Settings: fill in one page]
  C -->|as often as wanted| P[Trial]
  P --> C
  C -->|Save and turn on| D[Overview]
  B -->|yes| D
```

Anyone who has already set up the command line program goes straight to the overview.

## Where to find what

```text
Invoice2mail
│
├─ Übersicht        Läuft alles? Was ist zu tun?
│
├─ Rechnungen       alle PDFs und ihr Versand
│   └─ Filter: Alle · Noch nicht gesendet
│
├─ Verlauf          alle Abrufe, auch ausgefallene
│   └─ Abruf öffnen: Einzelheiten, technisches Protokoll
│
├─ Einstellungen    eine Seite, auch für die Einrichtung
│   ├─ 1 Konten
│   ├─ 2 Startdatum
│   ├─ 3 Ordner
│   ├─ 4 E-Mail
│   ├─ 5 Automatik
│   └─ Probelauf, Speichern
│
└─ Hilfe            unten in der Leiste
```

A fixed bar on the left leads to the areas. There are no tabs.

## Setup and settings: one page

The page has five sections below each other. **The section being worked on is open.** Finished sections shrink to one line with the most important information. Usually everything fits on one screen, otherwise the page scrolls.

- **Closing:** a section closes when it is finished and the user continues in the next one. It can also be closed by hand.
- **Opening:** a click on the line shows everything again. Several sections may be open at the same time.
- **Problems stay open:** a section with an error never closes by itself.
- **No fixed order:** later sections can be opened at any time.

### In the middle of setup

Account and start date are finished, the folder is being worked on:

```text
  ▸ 1  Konto         ✓ O2, name@beispiel.de
  ───────────────────────────────────────────────────────────
  ▸ 2  Startdatum    ✓ ab 01.11.2026, 2 Rechnungen
  ───────────────────────────────────────────────────────────
  ▾ 3  Ordner

       Wohin sollen die PDFs?
       [ Google Drive / Rechnungen ]  [ Auswählen ]
       ✓ Speichern klappt
       Tipp: In Google Drive hast du sie überall.

  ───────────────────────────────────────────────────────────
  ▸ 4  E-Mail        ○ noch offen
  ───────────────────────────────────────────────────────────
  ▸ 5  Automatik     ○ noch offen
  ═══════════════════════════════════════════════════════════
  [ Probelauf ]                 [ Speichern und einschalten ]
```

### Everything finished

The page also looks like this later under "Einstellungen":

```text
  ▸ 1  Konto         ✓ O2, name@beispiel.de
  ▸ 2  Startdatum    ✓ ab 01.11.2026, 2 Rechnungen
  ▸ 3  Ordner        ✓ Google Drive / Rechnungen
  ▸ 4  E-Mail        ✓ an belege@beispiel.de
  ▸ 5  Automatik     ✓ täglich um 06:00
```

A click on "Startdatum" shows which invoices these are:

```text
  ▾ 2  Startdatum

       Rechnungen ab  [ 01.11.2026  📅 ]

       ✓ 12.12.2026   O2
       ✓ 12.11.2026   O2
       – 12.10.2026   O2   liegt davor, wird nicht geladen
```

### All sections open

```text
  Einstellungen
  ═══════════════════════════════════════════════════════════

  1  Woher kommen die Rechnungen?

     Anbieter      [ O2           ▾ ]
     Benutzername  [ name@beispiel.de       ]
     Passwort      [ ••••••••••             ]  [ Anmelden ]
                   ✓ Angemeldet, 3 Rechnungen gefunden
     [ + Weiteres Konto ]

  ───────────────────────────────────────────────────────────
  2  Ab wann?

     Rechnungen ab [ 01.11.2026   📅 ]
                   ✓ 12.12.2026   ✓ 12.11.2026   – 12.10.2026

  ───────────────────────────────────────────────────────────
  3  Wohin speichern?

     Ordner        [ Google Drive / Rechnungen ] [ Auswählen ]
                   ✓ Speichern klappt
                   Tipp: In Google Drive hast du sie überall.

  ───────────────────────────────────────────────────────────
  4  Per E-Mail weiterschicken?          [ An ●─ ]

     Senden an     [ belege@beispiel.de     ]
     Dein Postfach [ ich@beispiel.de        ]
     Passwort      [ ••••••••••             ]
     [ Verbindung testen ]  [ Testmail senden ]
                   ✓ Testmail verschickt

  ───────────────────────────────────────────────────────────
  5  Automatisch abrufen?                [ An ●─ ]

     Täglich um    [ 06:00 ]
                   Schläft der Computer, wird es beim Aufwachen
                   nachgeholt.

  ═══════════════════════════════════════════════════════════
  [ Probelauf ]                 [ Speichern und einschalten ]
```

The bottom line with the two buttons stays visible while scrolling. If something is missing, it says so there, for example "Noch offen: Ordner", and a click leads to it.

- **SMS code:** if O2 asks for one, the field appears directly below the password.
- **Only save:** if section 4 is off, its fields disappear.
- **Rarely needed fields are hidden:** own mail server, another address for problem reports, mailing per account. The app recognizes common mail providers by itself.

### Trial

The trial uses what is on the page at that moment. The result appears on the same page, above the buttons:

```text
  ───────────────────────────────────────────────────────────
  Ergebnis des Probelaufs                          ✓ geklappt

     ✓ Bei O2 angemeldet
     ✓ 2 Rechnungen geladen            [ PDFs ansehen ]
     ✓ 2 Mails an dich selbst geschickt (ich@beispiel.de)

     Das war nur zur Probe. An belege@beispiel.de ging nichts.
     [ Verwerfen und nochmal ]
  ═══════════════════════════════════════════════════════════
  [ Probelauf ]                 [ Speichern und einschalten ]
```

It saves to its own test folder and sends mail only to the user. It can be repeated as often as wanted or left out.

### Save and turn on

Before the first real delivery the app asks once: "2 Rechnungen gehen jetzt an belege@beispiel.de. Danach täglich um 6:00. Einverstanden?" The first real run already goes through the schedule. If it succeeds, the automatic run is proven to work and the overview shows "An".

## Overview

```text
┌──────────────┬─────────────────────────────────────────────┐
│              │  ✓ Alles läuft.                             │
│ ▌Übersicht   │                                             │
│  Rechnungen  │  Automatischer Abruf   An, täglich 6:00     │
│  Verlauf     │  Zuletzt erfolgreich   heute, 6:00          │
│  Einstell.   │  Nächster Abruf        morgen, 6:00         │
│              │  [ Jetzt abrufen ]  [ Vorschau ]            │
│              │ ─────────────────────────────────────────── │
│              │  Konten                                     │
│              │  O2 privat     letzte Rechnung 12.12.2026   │
│              │ ─────────────────────────────────────────── │
│              │  Versand an    belege@beispiel.de           │
│              │  PDFs liegen   Google Drive / Rechnungen    │
│              │                [ Im Finder zeigen ]         │
│  Hilfe       │                                             │
└──────────────┴─────────────────────────────────────────────┘
```

If something needs attention, it stands at the very top, always with the matching button:

```text
│  ! O2 möchte deine Anmeldung per SMS bestätigen.           │
│    Seit gestern wurden keine Rechnungen abgerufen.         │
│                                       [ Jetzt anmelden ]   │
```

| What happened | Button |
|---|---|
| SMS code or new password needed | Jetzt anmelden |
| Connection broke while sending (orange) | Rechnung ansehen |
| Mail server not reachable | Erneut senden |
| Run missed | Jetzt abrufen |
| PDF missing | Was kann ich tun? |
| Schedule missing or broken | Reparieren |

## Invoices

```text
┌──────────────┬─────────────────────────────────────────────┐
│  Übersicht   │ [Alle]  Noch nicht gesendet 0      [Suche ] │
│ ▌Rechnungen  │                                             │
│  Verlauf     │  Datum       Konto       Versand            │
│  Einstell.   │  12.12.2026  O2 privat   ✓ gesendet 13.12.  │
│              │  12.11.2026  O2 privat   ✓ gesendet 13.11.  │
│              │ ─────────────────────────────────────────── │
│              │  12.12.2026 · O2 privat · Nr. 000123        │
│              │  Gesendet am 13.12. an belege@beispiel.de   │
│              │  [ PDF öffnen ]  [ Im Finder zeigen ]       │
│  Hilfe       │  [ Nochmal senden ]                         │
└──────────────┴─────────────────────────────────────────────┘
```

Normally an invoice is **sent**, **not sent yet** or **only saved**. There is nothing to tick off or confirm.

### Exception: the connection breaks while sending

In rare cases the connection breaks exactly when the message was transmitted but the mail server has not answered that it accepted it. Then it is really unclear whether the message went out. Only in this case the invoice is marked **orange** and has two additional buttons. The app does not send it again by itself, so that no invoice ends up twice in the bookkeeping.

```text
  Datum       Konto       Versand
  12.12.2026  O2 privat   ⚠ Verbindung abgebrochen   (orange)
  12.11.2026  O2 privat   ✓ gesendet 13.11.
  ───────────────────────────────────────────────────────────
  12.12.2026 · O2 privat · Nr. 000123

  ⚠ Die Verbindung ist beim Senden abgebrochen. Es ist unklar,
    ob die Mail angekommen ist. Schau bei belege@beispiel.de
    oder in deiner Buchhaltung nach, damit sie nicht doppelt
    gesendet wird.

  [ Ist angekommen ]  [ Nochmal senden ]
  [ PDF öffnen ]  [ Im Finder zeigen ]
```

"Ist angekommen" turns it into a normal "gesendet". The overview shows the case in orange as well and leads directly to this invoice. The same applies if it is no longer known after restoring a backup whether an invoice was sent.

There is no separate outbox. Whether an invoice was sent belongs to the invoice and is a filter here.

## History

```text
┌──────────────┬─────────────────────────────────────────────┐
│  Übersicht   │  Heute   6:00  ✓ keine neuen Rechnungen     │
│  Rechnungen  │  1.1.    6:00  – ausgefallen, Computer war  │
│ ▌Verlauf     │                  wohl aus                   │
│  Einstell.   │  31.12. 14:10  ✓ 1 neu, 1 gesendet (v. Hand)│
│              │  31.12.  6:00  ! O2 wollte einen SMS-Code   │
│              │ ─────────────────────────────────────────── │
│              │  31.12., 6:00 · automatisch                 │
│              │  O2 privat: Anmeldung nicht möglich         │
│  Hilfe       │  [ Jetzt anmelden ]  [ Protokoll ansehen ]  │
└──────────────┴─────────────────────────────────────────────┘
```

## Changing something later

"Einstellungen" opens the same page, already filled in. The button is then called "Änderungen speichern". At the very bottom there is an additional section:

```text
  ───────────────────────────────────────────────────────────
  Dateien auf diesem Computer
     Einstellungen   ~/Library/…          [ Im Finder zeigen ]
     Datenbank       ~/Library/…          [ Im Finder zeigen ]
     Protokoll       ~/Library/Logs/…     [ Im Finder zeigen ]

  Ganz neu anfangen                       [ Zurücksetzen … ]
     Achtung: Alte Rechnungen könnten dann ein zweites Mal
     verschickt werden.
```

## macOS, Windows and Linux

The app looks the same on all three systems and can do the same. The sketches use the Mac as an example. Only these things differ:

| | macOS | Windows | Linux |
|---|---|---|---|
| The automatic run is started by | launchd | Task Scheduler | a systemd timer |
| Button next to the PDF | Im Finder zeigen | Im Explorer zeigen | Im Ordner zeigen |
| Passwords are stored in | Keychain | Credential Manager | the keyring of the desktop, for example GNOME |

The app does not show the technology in the first row. It only says "Automatisch abrufen: An, täglich um 06:00" everywhere.

## What happens in the background

```mermaid
flowchart LR
  U[User] --> A[App]
  A -->|starts| C[invoice2mail]
  Z[Schedule, daily] -->|starts| C
  C --> P[O2 and Vodafone]
  C --> O[PDF folder]
  C --> M[Mail to the recipient]
  C -->|result| A
```

The app may be closed. The schedule starts the command line program directly, and the app shows what happened the next time it is opened.

## Decided

1. **Four areas plus help.** The outbox is a filter in the invoices. The automatic run is on the overview and in the settings.
2. **Setup and settings are the same page,** so there is only one place to know.
