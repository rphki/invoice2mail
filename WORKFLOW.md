# Development workflow

Day-to-day checks run locally. GitHub Actions run the expensive builds and platform tests only for a release or on request.

## Setup

Once per clone:

```bash
git config core.hooksPath .githooks      # fast checks before a commit, all matching ones before a push
cargo install --locked cargo-deny        # dependency check
brew install actionlint                  # only needed for changes to .github/
```

Rust comes from [rustup](https://rustup.rs). If `cargo` is not on the `PATH`, run `. "$HOME/.cargo/env"`. On Linux, `cargo` also needs a C compiler.

The desktop app also needs Node.js. Once per clone: `npm --prefix app install`. Start it with `scripts/bundle-cli.sh` and then `npm --prefix app exec tauri dev`.

The local `cargo deny check` uses [deny.toml](deny.toml) to include all features, matching the GitHub dependency job. Run `cargo deny --all-features check` to request that scope explicitly.

## A change

1. `git fetch origin && git switch -c feature/IM-nnnn-slug origin/main`
2. Write the change spec if one is needed, see [change-specs/README.md](change-specs/README.md).
3. Implement, with `cargo check` and targeted tests.
4. `scripts/checks.sh` runs the checks that match the change; `scripts/checks.sh all` runs everything.
5. Commit, push, open a pull request against `main`. No checks run there, so state in the pull request what ran locally.
6. The maintainer merges, or asks for it.

## GitHub Actions

| Workflow | Starts | Does |
|---|---|---|
| `ci.yml` | Dependabot pull requests, on Ubuntu | format, Clippy, tests, `cargo deny` |
| | weekly on `main` | `cargo deny` |
| | by hand | the checks on the chosen systems |
| | as part of a release | everything on Linux, macOS and Windows |
| `codeql.yml` | weekly, by hand, as part of a release | security scan of the code and the workflows |
| `release.yml` | a new version in `Cargo.toml` reaches `main`, or by hand | full checks, builds, draft release. The Linux ARM64 musl build sets `CFLAGS_aarch64_unknown_linux_musl=-mno-outline-atomics` so GCC inlines atomics that would otherwise need libgcc |

Start one by hand under *Actions → workflow → Run workflow*, or with:

```bash
gh workflow run ci.yml -f linux=true -f macos=true -f windows=true
gh workflow run release.yml              # checks and builds only, creates no release
```

## Release

1. In a pull request, set the version in `Cargo.toml`, run `cargo check` to update `Cargo.lock`, and rename `## [Unreleased]` in `CHANGELOG.md` to `## [X.Y.Z] - YYYY-MM-DD` with a new empty `## [Unreleased]` above it.
2. Merging it starts `release.yml`: full checks on all three systems, then the builds, then a draft release with `SHA256SUMS`.
3. Check that there are no open findings under *Security → Code scanning*. The workflow does not stop on them.
4. Download the program for your own system from the draft and try it.
5. The maintainer clicks *Publish release*. This creates the tag. Never push a tag by hand.

If a run fails, fix it on `main` and start `release.yml` by hand with *Prepare a draft release* ticked. Never replace files of a published release; publish a new patch version.

The macOS and Windows programs are not signed.

## GitHub settings

Intended state, to be set by the maintainer:

- `main`: changes only through pull requests with all conversations resolved, no approval needed, no force push, no deletion, no exceptions. No required checks, because pull requests start none.
- Head branches are deleted after a merge.
- Private vulnerability reporting, Dependabot alerts, Dependabot security updates, secret scanning and push protection are on.
- CodeQL runs from `codeql.yml`; the default setup stays off, the two exclude each other.

## CLI and packaging

Build with `cargo build --locked`. Check `target/debug/invoice2mail --help` and `--version` without portal access. Even a download preview contacts the portal. `send`, `test-mail` and an unattended `run` contact the mail server.

The release workflow packages `invoice2mail` (Windows adds `.exe`) with the example configuration, README and license.
