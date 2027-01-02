#!/usr/bin/env bash
# Builds the command line program and copies it where Tauri expects the sidecar.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
profile="${1:-debug}"
if [ "$profile" = release ]; then
  cargo build --locked --release
  src="target/release/invoice2mail"
else
  cargo build --locked
  src="target/debug/invoice2mail"
fi
triple=$(rustc --print host-tuple)
mkdir -p src-tauri/binaries
dest="src-tauri/binaries/invoice2mail-cli-${triple}"
case "$(uname -s)" in
  MINGW* | MSYS* | CYGWIN*) src="${src}.exe"; dest="${dest}.exe" ;;
esac
cp "$src" "$dest"
echo "Bundled $dest"
