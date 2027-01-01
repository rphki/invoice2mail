---
status: implemented
updated: 2027-01-01
---

# IM-0002: Provider interface

- **Type:** Change
- **Previous step:** [IM-0001](IM-0001-repository-setup.md)
- **Next step:** [IM-0003](IM-0003-credentials-authentication.md)
- **Target:** [invoice2mail specification](../SPEC.md)

## Summary

Keep the existing O2 and Vodafone portal clients while separating access to invoices from credential storage.

## Motivation

Constructing a source currently reads the keyring, signs in, and discovers contracts. This makes it hard to test a provider independently or guarantee a read-only preview.

## Scope

Change the provider contract and adapt existing callers. Keep the Papermill commands, destinations, package name, and storage operational until IM-0007. Do not redesign the portal protocols.

## Behaviour

Report a missing usable document for an eligible invoice. Collapse repeated references to the same document. When the same invoice number points to conflicting documents, report the conflict and skip the entire affected identity. Continue with other valid invoices.

## Technical approach

Pass credentials and interaction permissions into the provider. Return updated O2 device credentials to the caller. Keep list and download operations in `src/sources/`. Distinguish rejected passwords, expired or rejected sessions, required verification, and other errors. IM-0003 owns retry and persistence policy.

Collect candidates across contracts before populating the lookup map. Preserve enough information to report item-level errors. Use small invented provider responses to test mapping and filtering without a live service.

## Privacy and security

Remove raw response dumps, header logging, and body previews containing customer data. Keep diagnostics limited to the operation, provider, and safe error context.

## Acceptance criteria

- Provider tests need no OS keyring, real account, or external service.
- The same invoice reference listed twice yields one item. Conflicting references yield an error and no downloadable item for that identity.
- Missing documents are reported for eligible entries. Unrelated valid entries remain available.
- Tests distinguish password, session, and verification errors. Synthetic sensitive markers appear in neither logs nor temporary files.
- The existing CLI still builds and exercises both adapters through the revised interface.

## Doc updates

Update `ARCHITECTURE.md` for provider boundaries and `CHANGELOG.md` for visible diagnostics.

## Implementation notes

- Compare the full download reference within each account. Different contracts with the same invoice number are treated as a conflict until the portals provide evidence that the references are interchangeable.
- O2 still selects the first usable document. The meaning of its document types and the behaviour of shared invoices across contracts remain unverified. Vodafone checks all invoice-category references.
- Synthetic tests cover both adapters. Live logins, SMS delivery and keyring integration remain unverified. IM-0003 owns replacement and retry policy, account-specific device storage and handling refreshed cookies with a changed domain or path.
