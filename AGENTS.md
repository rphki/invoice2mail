# Guide for coding agents

The only instruction file for all coding agents (Claude Code, Codex, Cursor and others) and people working in this repository.

invoice2mail: a command line program for Linux, macOS and Windows that downloads invoices from O2 and Vodafone, archives the PDFs locally and delivers them by email. A desktop app controls that program. It is a fork of [Papermill](https://github.com/DASPRiD/papermill).

**The rewrite is implemented, its first release is 0.3.0.** The desktop app is in the repository. `SPEC.md` describes the intended behaviour and `ARCHITECTURE.md` the code. Real accounts, mailboxes and scheduled sessions are unverified, see [IM-0011](change-specs/IM-0011-finalize-invoice2mail.md). The signed Mac test of the app is [IM-0022](change-specs/IM-0022-macos-app-build.md).

| File | What it contains | Read it when |
|---|---|---|
| [ARCHITECTURE.md](ARCHITECTURE.md) | the existing code: modules, data flow, storage | always, before you work on code |
| [SPEC.md](SPEC.md) | what invoice2mail does and why | you implement or change behaviour |
| [PAPERMILL-REVIEW.md](PAPERMILL-REVIEW.md) | known problems of the inherited code | you reuse or replace inherited code |
| [WORKFLOW.md](WORKFLOW.md) | setup, branches, checks, GitHub Actions, releases, GitHub settings | you start or submit work, or a release is requested |
| [change-specs/](change-specs/README.md) | one spec per change or fix, naming rules, template | you start or implement a change |
| [docs/app-design.md](docs/app-design.md) | agreed screens and flows of the desktop app, with sketches and the approved mockup | you plan or build the app |
| [HANDOVER.md](HANDOVER.md) | where the desktop app was paused and how to continue | you start to build the app |
| [STATUS.md](STATUS.md) | where the project stands and the next step | you plan, or finish a step |

## Task lifecycle

- **Discussion, inspection and review are read-only.** For a plan or proposal, change nothing and wait. Respect pauses and "only locally".
- **Start a change** from the freshly fetched `main` on a new branch, never on `main` itself. Write the change spec first if one is needed.
- **Do only what was requested:** no extra features, frameworks, abstractions or infrastructure. Ask before taking on more.
- **Finish** with the local checks, the updated documents, a commit, a push and a pull request against `main`. Report what ran, what did not and what is unverified.
- **Never merge, tag or publish** without being asked. Check that a pull request is still open before pushing to its branch; if it was merged, continue on a new branch.
- Preserve edits you did not make. Never stash, discard, force-push or include them silently.
- **Progress lives in files:** note open points in the change spec or in `STATUS.md`, so that work can continue in a fresh session.

After a change, keep the documents current:

| Changed | Update |
|---|---|
| code structure, storage, data flow | `ARCHITECTURE.md`, in the same pull request |
| planned behaviour | `SPEC.md` |
| build, checks, GitHub Actions, releases | `WORKFLOW.md` |
| anything users notice | `CHANGELOG.md`, section `Unreleased` |

## Language

**English in the repository:** everything that lands in the repository is written in English: README, ARCHITECTURE, SPEC, `STATUS.md`, change specs, instructions for agents, comments, commit messages and pull requests. This holds even if the conversation with the maintainer is in German. Only texts for users of the product are in the languages of the product.

## Project status in `STATUS.md`

A repository can have a `STATUS.md` in its root. The maintainer's project dashboard shows its front matter. The file is optional: if it is missing, nothing is missing, so do not create an empty one.

- **Fields, all optional:** `status` (`active`, `stable`, `paused`, `inactive`), `note`, `next_step`, `waiting_for` (`raphael`, `agent`), `priority` (`high`, `medium`; leave it out for normal), `updated` (last checked, `YYYY-MM-DD`). Projects marked `inactive` are no longer developed and appear dimmed at the end of the list. All of the maintainer's repositories share these names.
- **Only what the repository does not already show:** decisions, reasons, the next step. No versions, open specs or releases.
- **Never secret:** the status is not hidden context. What not everyone may read belongs neither here nor in another note.
- **`HANDOVER.md`**, also optional, holds the detailed handover when one line is not enough. The dashboard links it, but only `next_step` becomes a task. If you change one of the two files, check the other.
- **Upkeep:** if you change the project and find a `STATUS.md`, check that it is still true. Do not invent anything.
- **`workbench.yaml`** tells the same dashboard how to list this repository: name, IDE, start command, port and the file that holds the version. If you change one of these, update it. Nothing secret belongs in it.

<!-- Shared standard for the maintainer's Tauri and Rust projects. Keep this section identical in all of them. -->
## Checks and security

- **Local checks are the default.** Before a commit, run the checks that match the change (see *Local checks by change*) and report what ran and what did not.
- **Pull requests, pushes and merges start no CI checks and no CodeQL scan,** except the merge of a new version, which starts the release. This includes dependency changes made by hand: run the audits locally.
- **Dependabot pull requests** are the exception, because nobody has tested them locally: audits, format, Clippy, tests and frontend run automatically, on Ubuntu only.
- **Weekly:** `cargo deny`, the npm audit and the CodeQL security scan run on `main`; Dependabot proposes updates. Fix failed audits and CodeQL findings soon, they do not go away by themselves.
- **Windows, macOS and Linux on request.** Suggest a manual run when a change contains platform-specific code, but start it only when the maintainer agrees.
- **Releases** always require the full checks on all three systems. Never skip, weaken or work around them. Before publishing, run CodeQL on `main` and check that there are no open findings. Never start a release as a test without being asked.
- **GitHub settings:** `main` accepts changes only through pull requests, and Dependabot alerts and security updates are on. Actions are pinned to commit SHAs.

## Local checks by change

`scripts/checks.sh` selects and runs the checks for the current branch; `scripts/checks.sh all` runs everything. The Git hooks run the fast ones before a commit and all matching ones before a push. Never skip the hooks with `--no-verify` without being asked. Report checks the script lists as `unavailable`.

The selection, defined in the script (keep both in step):

| Change | Checks |
|---|---|
| only Markdown, `LICENSE`, `.gitignore` | none |
| `.github/` | `actionlint`; report that the workflow itself has not run |
| `scripts/`, `.githooks/` | Bash syntax |
| `deny.toml` | `cargo deny check` |
| `Cargo.toml`, `Cargo.lock` | the Rust checks and `cargo deny check` |
| `app/`, `src-tauri/` | the Rust checks, Clippy and tests of `src-tauri`, frontend lint, and outside a commit also frontend tests, the frontend build and `npm audit` |
| anything else | the Rust checks: `cargo fmt`, Clippy, tests |

## Rules

- **Never use real accounts without being asked:** no sign-in at O2 or Vodafone, no SMS request and no email to real addresses in tests.
- **Never output or log secrets:** passwords, cookies, tokens, SMS codes. Customer data such as names, phone numbers and invoices does not belong in the repository either; test data is invented.
- **Dependencies** are added sparingly.

## Commits

- Imperative English subject line (≤ 72 characters), blank line, bullet list of changes.
- Do not change the Git identity.

## Working style

- **Fast inner loop:** `cargo check`, then targeted tests (`cargo test <name>`). Run the checks that match the change once at the end of a step. Repeat them only after a change or a failure.
- **Be economical:** the maintainer's usage limit is tight. Take the smallest route that fulfils the request, and fix problems in a targeted way instead of rewriting.
- Large or generated files and long logs never go into the context. Keep command output short (`-q`, `| tail`).
- **Ask before costly extra steps** such as builds on all systems or extensive research.
- Install tools or packages only after asking.
