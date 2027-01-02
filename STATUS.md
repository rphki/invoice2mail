---
status: active
note: Downloads, delivery and failure notifications are implemented. O2, mail delivery and scheduled runs work with a real account on macOS.
next_step: Watch the daily run on macOS and test Vodafone. The JSON mode for the desktop app reports results, next are questions and new commands (IM-0021) when the maintainer says so
waiting_for: raphael
updated: 2027-01-02
---

# Status

The command line program is implemented and works on macOS with a real O2 account and mail provider, including a scheduled run. Vodafone and real use on Windows and Linux are untested. [IM-0011](change-specs/IM-0011-finalize-invoice2mail.md) lists the evidence and the open verification. IM-0012 to IM-0014 prepare the code for a desktop app that controls the command line program. It is planned and designed, but not started, see [HANDOVER.md](HANDOVER.md). [IM-0021](change-specs/IM-0021-app-interface.md) describes the interface. It comes first and is partly implemented, [IM-0016](change-specs/IM-0016-app-foundation.md) to [IM-0020](change-specs/IM-0020-app-release.md) describe the app. IM-0015 lets the user discard queued mail of a removed account. There is no release yet.
