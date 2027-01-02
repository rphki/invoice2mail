# Handover: desktop app

State of 2027-01-02. The desktop app is built: window, screens, connection to the command line program, setup, schedule, help and About window. The signed Mac test is [IM-0022](change-specs/IM-0022-macos-app-build.md) and stays proposed. Signing and installers of a release stay with IM-0020 and need the maintainer's credentials.

## What is ready

| What | Where |
|---|---|
| Screens, flows and design decisions | [docs/app-design.md](docs/app-design.md) |
| Clickable mockup in HTML and CSS | [docs/app-design/mockup.html](docs/app-design/mockup.html), open it in a browser |
| Pictures of the states | [docs/app-design/screens/](docs/app-design/screens/) |
| Icon | [docs/app-design/icon/icon.svg](docs/app-design/icon/icon.svg) |
| Behaviour and technical approach | change specs IM-0016 to IM-0022 |

## The idea in short

The app is a remote control for the command line program, which stays as it is. It brings that program along, starts it for every action and shows the results. The schedule of the system starts the same program directly. The app is for people who never open a terminal, on macOS, Windows and Linux.

## Order of the work

1. [IM-0021](change-specs/IM-0021-app-interface.md): JSON mode of the command line program.
2. [IM-0016](change-specs/IM-0016-app-foundation.md): window, navigation and connection.
3. [IM-0017](change-specs/IM-0017-app-overview.md): overview and invoices.
4. [IM-0018](change-specs/IM-0018-app-setup.md): setup and settings on one page.
5. [IM-0019](change-specs/IM-0019-app-schedule.md): automatic run and history.
6. [IM-0020](change-specs/IM-0020-app-release.md): help, About window, installers and signing.
7. [IM-0022](change-specs/IM-0022-macos-app-build.md): signed local Mac build, saved passwords and Google Drive. Proposed, not started.

## Still open

- Windows and Linux: the automatic run and the saved passwords are untested in real use. Test them on real computers before a release.
- Google Drive: whether PDFs that are only kept online can be sent and checked, see IM-0018.
- Signed local Mac build: saved passwords and Google Drive, see IM-0022.
- Signing needs the Apple and Microsoft credentials as secrets of this repository. The maintainer sets them.
- English texts of the app. The mockup is in German.

## To continue

Read this file and [docs/app-design.md](docs/app-design.md). The remaining work is the signed Mac test in IM-0022, then signing and installers in IM-0020.
