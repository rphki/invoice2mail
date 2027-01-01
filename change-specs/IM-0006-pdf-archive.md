---
status: proposed
updated: 2027-01-01
---

# IM-0006: PDF archive

- **Type:** Feature
- **Previous step:** [IM-0005](IM-0005-invoice-state.md)
- **Next step:** [IM-0007](IM-0007-invoice-download.md)
- **Target:** [invoice2mail specification](../SPEC.md)

## Summary

Save each original PDF once at a stable location in a local year directory.

## Motivation

A file at the final path should represent a complete write. Existing copies need verification before registration or delivery.

## Scope

Implement archive paths, basic PDF checks, durable publication and checksum comparison. Use the relative path and SHA-256 representation from IM-0005. Leave portal calls and database orchestration to IM-0007.

## Behaviour

Use `{year}/{date}_{account}_{number}.pdf` based on the issue date. Preserve leading zeros. Replace unsafe filename characters, reject collisions, and keep all file operations inside the archive. Reject empty data, a missing PDF header, or a missing `%%EOF` marker in the final 1,024 bytes.

## Technical approach

Hash the original bytes. Write a unique, exclusively created temporary file in the target directory. Flush and sync it, publish atomically without replacement, and sync directory changes where supported. Clean up owned temporary files on handled failures. Return enough information to distinguish new publication, identical content, and conflict. Verify bytes again when reading for delivery.

## Privacy and security

Use user-only permissions where supported. Reject unsafe paths and directory redirections outside the archive. Use generated fixtures with no customer information. PDF checks catch obvious corruption only.

## Acceptance criteria

- Exact input bytes and expected digest survive publication. Year and filename match the example in SPEC.md.
- Boundary tests cover the final 1,024 bytes, empty responses, HTML, and truncated documents.
- Simulated write interruption never exposes a partial final file. A concurrent creator cannot be overwritten.
- Existing equal and unequal files are distinguished without modification. Altered or missing files fail the delivery check.

## Doc updates

Document archive layout, guarantees, and platform-specific limitations in `ARCHITECTURE.md`.
