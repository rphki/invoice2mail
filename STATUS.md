---
status: active
note: The application switch comes after the provider, configuration, state and archive work
next_step: Review the native credential store fix before refreshing the PDF archive branch
waiting_for: raphael
updated: 2027-01-01
---

# Status

The [credential store fix](change-specs/FIX-0001-platform-credential-stores.md) removes the unused backend that blocked the dependency audit for [PDF archiving](change-specs/IM-0006-pdf-archive.md). Keep the inherited application operational until the [switch to invoice2mail](change-specs/IM-0007-invoice-download.md).
