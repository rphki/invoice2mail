#!/usr/bin/env bash
# Runs the local checks that match a change (AGENTS.md, "Local checks by change").
#
#   scripts/checks.sh            checks for everything that differs from origin/main
#   scripts/checks.sh commit     fast checks for the staged files (pre-commit hook)
#   scripts/checks.sh all        every check
#
# Works with the Bash 3.2 that macOS ships and with Git Bash on Windows.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"

mode="${1:-changes}"
case "$mode" in changes | commit | all) ;; *) echo "Usage: scripts/checks.sh [changes|commit|all]" >&2; exit 64 ;; esac

changed_files() {
  git diff --cached --name-only --no-renames
  [ "$mode" = commit ] && return
  git diff --name-only --no-renames
  git ls-files --others --exclude-standard
  git diff --name-only --no-renames "$base" HEAD
}

rust=false deny=false workflows=false scripts=false frontend=false
if [ "$mode" = changes ] && ! base=$(git merge-base origin/main HEAD 2> /dev/null); then
  echo "No common commit with origin/main: running all checks."
  mode=all
fi
if [ "$mode" = all ]; then
  rust=true deny=true workflows=true scripts=true frontend=true
else
  files=$(changed_files)
  while IFS= read -r file; do
    case "$file" in
      "" | *.md | LICENSE | .gitignore) ;;
      .github/*) workflows=true ;;
      scripts/* | .githooks/*) scripts=true ;;
      deny.toml) deny=true ;;
      Cargo.toml | Cargo.lock) rust=true deny=true ;;
      app/* | src-tauri/*) frontend=true rust=true ;;
      *) rust=true ;;
    esac
  done <<< "$files"
fi

# A hook's GIT_* variables must not reach the checks. Graphical Git clients may lack cargo.
unset GIT_DIR GIT_INDEX_FILE GIT_WORK_TREE GIT_PREFIX
PATH="$PATH:$HOME/.cargo/bin"

passed="" failed="" unavailable=""
check() {
  local name="$1"
  shift
  echo "==> $name"
  if "$@"; then passed="$passed $name"; else failed="$failed $name"; fi
}
syntax() {
  local file status=0
  for file in scripts/*.sh .githooks/*; do bash -n "$file" || status=1; done
  return $status
}

if $scripts; then check script-syntax syntax; fi
if $workflows; then
  if command -v actionlint > /dev/null; then check actionlint actionlint; else unavailable="$unavailable actionlint"; fi
fi
if $rust; then
  check format cargo fmt --all --check
  check clippy cargo clippy --quiet --all-targets --locked -- -D warnings
  if [ "$mode" != commit ]; then check tests cargo test --quiet --all-targets --locked; fi
fi
if $frontend; then
  if [ -d app/node_modules ]; then
    check frontend-lint npm --prefix app run lint
    if [ "$mode" != commit ]; then
      check frontend-test npm --prefix app test
      check frontend-build npm --prefix app run build
    fi
  else
    unavailable="$unavailable frontend"
  fi
  if [ "$mode" != commit ]; then
    check app-clippy cargo clippy --quiet --manifest-path src-tauri/Cargo.toml --all-targets --locked -- -D warnings
    check app-tests cargo test --quiet --manifest-path src-tauri/Cargo.toml --all-targets --locked
  fi
fi
if $deny && [ "$mode" != commit ]; then
  if command -v cargo-deny > /dev/null; then check cargo-deny cargo deny check; else unavailable="$unavailable cargo-deny"; fi
fi
if $frontend && [ "$mode" != commit ]; then
  if [ -d app/node_modules ]; then check npm-audit npm --prefix app audit --omit=dev; else unavailable="$unavailable npm-audit"; fi
fi

echo "Local checks: passed:${passed:- none} | failed:${failed:- none} | unavailable:${unavailable:- none}"
[ -z "$failed" ]
