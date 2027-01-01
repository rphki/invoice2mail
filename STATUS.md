---
status: active
note: The application switch comes after the provider, configuration, state and archive work
next_step: Review the credential store fix and trace removal before refreshing the PDF archive branch
waiting_for: raphael
updated: 2027-01-01
---

# Status

The [credential store fix](change-specs/FIX-0001-platform-credential-stores.md) and [recorder removal](change-specs/FIX-0002-retire-trace-tool.md) address the two dependency audit failures. Refresh [PDF archiving](change-specs/IM-0006-pdf-archive.md) once both fixes are on main.
