---
status: proposed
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

## Open questions

SPEC.md gives a 20 MB example for one service. Decide which limit applies when the SMTP server advertises no limit and the recipient's limit is unknown.

## Acceptance criteria

- Decoded attachment bytes equal the original input. The test message contains no invoice.
- An oversized encoded message fails before submission. A local check never increments delivery attempts.
- Certificate or upgrade failure stops submission. A rejected password never replaces a verified entry.
- Simulated responses cover final success, explicit rejection, and disconnection before the final reply.

## Doc updates

Document SMTP configuration and `test-mail` in `README.md`, update `ARCHITECTURE.md` and add an Unreleased entry.
