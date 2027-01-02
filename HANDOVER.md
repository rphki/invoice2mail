# Handover: desktop app

State of 2027-01-02. Planning and design of the desktop app are finished and approved by the maintainer. **Nothing of the app is built yet.** The JSON mode of the command line program is finished, see [docs/app-interface.md](docs/app-interface.md) and the open points under *Progress* in [IM-0021](change-specs/IM-0021-app-interface.md). Start the app itself only when the maintainer asks for it.

## What is ready

| What | Where |
|---|---|
| Screens, flows and design decisions | [docs/app-design.md](docs/app-design.md) |
| Clickable mockup in HTML and CSS | [docs/app-design/mockup.html](docs/app-design/mockup.html), open it in a browser |
| Pictures of the states | [docs/app-design/screens/](docs/app-design/screens/) |
| Icon | [docs/app-design/icon/icon.svg](docs/app-design/icon/icon.svg) |
| Behaviour and technical approach | change specs IM-0016 to IM-0021 |

## The idea in short

The app is a remote control for the command line program, which stays as it is. It brings that program along, starts it for every action and shows the results. The schedule of the system starts the same program directly. The app is for people who never open a terminal, on macOS, Windows and Linux.

## Order of the work

1. [IM-0021](change-specs/IM-0021-app-interface.md): JSON mode of the command line program.
2. [IM-0016](change-specs/IM-0016-app-foundation.md): window, navigation and connection. **Test first on the maintainer's Mac** whether the signed, bundled program can read the saved passwords and the Google Drive folder, from the app and from the schedule. If not, settle the approach before continuing.
3. [IM-0017](change-specs/IM-0017-app-overview.md): overview and invoices.
4. [IM-0018](change-specs/IM-0018-app-setup.md): setup and settings on one page.
5. [IM-0019](change-specs/IM-0019-app-schedule.md): automatic run and history.
6. [IM-0020](change-specs/IM-0020-app-release.md): help, About window, installers and signing.

## Still open

- Windows and Linux: the automatic run and the saved passwords are untested in real use. Test them on real computers before a release.
- Google Drive: whether PDFs that are only kept online can be sent and checked, see IM-0018.
- Signing needs the Apple and Microsoft credentials as secrets of this repository. The maintainer sets them.
- English texts of the app. The mockup is in German.

## To continue

Read this file, [docs/app-design.md](docs/app-design.md) and IM-0021. Check whether the command line program has changed since 2027-01-02 and adapt the specs if needed. Then start with IM-0016.
