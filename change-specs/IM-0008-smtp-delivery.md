---
status: implemented
updated: 2027-01-01
---

# IM-0008: SMTP delivery

- **Type:** Feature
- **Previous step:** [IM-0007](IM-0007-invoice-download.md)
- **Next step:** [IM-0009](IM-0009-outbox-recovery.md)
- **Target:** [invoice2mail specification](../SPEC.md)

## Summary

Send a test message and prepare the delivery of one archived invoice over authenticated SMTP.

## Motivation

The outbox must distinguish a confirmed handoff from a definite failure and an unknown outcome before it can decide whether to retry.

## Scope

Add the SMTP client, MIME construction, credential verification and `test-mail`. Leave queue processing to IM-0009. Use username and password only. OAuth and service-specific APIs are out of scope.

## Behaviour

Use mandatory STARTTLS or TLS from connection start with server certificate verification. Send one original PDF as an `application/pdf` attachment with an informative subject. Check limits against the encoded message. The clearly labeled test message has no attachment and does not affect invoice state.

## Technical approach

Evaluate `lettre` against the error classification requirements before adding it. Integrate the IM-0003 keyring policy. Save a new SMTP password only after successful authentication. Distinguish final acceptance, definite non-acceptance, and an unclear outcome.

Treat connection establishment, authentication and TLS setup failures and explicit 4xx or 5xx replies as definite failures. A lost final response is uncertain. Avoid implicit retransmission. A successful test confirms SMTP acceptance only.

## Privacy and security

Require TLS with no plaintext fallback. Keep authentication data, message bodies, and attachment contents out of logs. Use a local test transport with synthetic messages and no external recipients.

## Decisions

- **Client:** `lettre` 0.11 with its low-level asynchronous connection. Connecting, upgrading, signing in and submitting are separate calls, so each failure can be classified by stage. It never repeats a submission. It uses the operating system's certificate verification, like the portal clients.
- **Size limit:** the encoded message may have at most 20,000,000 bytes, or less if the server advertises a smaller `SIZE`. The recipient's limit is unknown and a later bounce would go unnoticed, so the 20 MB example in SPEC.md serves as the upper bound. Provider invoices are far smaller. There is no setting for it.
- **Password rejection:** only reply 535 counts as a rejected password and permits one interactive replacement. Other sign-in replies are reported with their code.
- **Time limits:** 60 seconds to connect and sign in, ten minutes to submit. Running out of time during submission is an unknown outcome.
- **Session reuse:** one session serves several messages. It is checked with `NOOP` before reuse, because a server may close it between messages.
- **Diagnostics:** server replies can quote logins. Only the stage and the SMTP code are reported.
- **Test dependencies:** `rcgen` and `tokio-rustls` run a local TLS server with an invented certificate, so that certificate and upgrade failures are exercised on every platform. They are not part of the program.

## Acceptance criteria

- Decoded attachment bytes equal the original input. The test message contains no invoice.
- An oversized encoded message fails before submission. A local check never increments delivery attempts.
- Certificate or upgrade failure stops submission. A rejected password never replaces a verified entry.
- Simulated responses cover final success, explicit rejection, and disconnection before the final reply.

## Doc updates

Document SMTP configuration and `test-mail` in `README.md`, update `ARCHITECTURE.md` and add an Unreleased entry.
