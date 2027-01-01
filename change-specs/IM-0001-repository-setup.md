---
status: implemented
updated: 2027-01-01
---

# IM-0001: Repository setup

- **Type:** Change

## Summary

The repository gets the working rules, local checks and release workflow of the maintainer's other Rust projects. The program itself does not change.

## Motivation

The fork came with Papermill's workflows: checks on every pull request, and release-plz, which needs credentials of the original project. Development should be fast, with local checks, and the expensive builds and platform tests should run only for a release or on request.

## Scope

- `AGENTS.md`, `WORKFLOW.md`, `STATUS.md`, `SECURITY.md`, change specs
- `scripts/checks.sh` and the Git hooks in `.githooks/`
- `ci.yml`, `codeql.yml`, `release.yml`, `dependabot.yml`, `deny.toml`
- dependency updates in `Cargo.lock`, because the inherited versions had known vulnerabilities

Out of scope: renaming the package, any change to the program code, signing of the macOS and Windows programs, a start test of the built programs (`--help` currently fails on systems without a credential store).

## Decisions

- **release-plz and `cd.yml` are removed.** `release.yml` replaces both.
- **`keyring` stays at 4.0.x.** Version 4.1 removed a function the inherited code calls.
- **`cargo deny` checks only what is released.** The optional developer tool `papermill-trace` depends on a version of `zip` with known vulnerabilities and has no fixed update.
- **`RUSTSEC-2026-0543` is ignored:** `chrono` is unmaintained, without a known vulnerability. Decide on a replacement during the rewrite.
- **No Node.js scripts:** the other projects use them for their frontend; here a shell script is enough.

## Acceptance criteria

- `scripts/checks.sh all` passes locally.
- An ordinary pull request runs no checks. If it changes dependencies or workflows, `ci.yml` is listed with skipped jobs.
- The Linux x86-64 release build works locally. Not verified yet: the other release builds, and the workflows have not run on GitHub.
