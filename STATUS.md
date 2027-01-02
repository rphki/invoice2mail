---
status: active
note: The command line program is released. O2, mail delivery and scheduled runs work with a real account on macOS. Vodafone cannot be tested here and stays open.
next_step: Start the desktop app with IM-0016 when the maintainer says so. Watch the daily run on macOS
waiting_for: raphael
updated: 2027-01-02
---

# Status

The command line program is implemented and released. It works on macOS with a real O2 account and mail provider, including a scheduled run. Real use on Windows and Linux is untested. Vodafone cannot be tested in this project and stays open. We rely on the original Papermill tests and compare our Vodafone client with upstream when Papermill updates it. [IM-0011](change-specs/IM-0011-finalize-invoice2mail.md) lists the remaining evidence. IM-0012 to IM-0014 prepare the code for a desktop app that controls the command line program. It is planned and designed, but not started, see [HANDOVER.md](HANDOVER.md). [IM-0021](change-specs/IM-0021-app-interface.md) describes the interface. It is implemented, [IM-0016](change-specs/IM-0016-app-foundation.md) to [IM-0020](change-specs/IM-0020-app-release.md) describe the app. IM-0015 lets the user discard queued mail of a removed account.
