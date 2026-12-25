#!/bin/bash
# Builds the installer:
#   installer.sh          the Windows setup, from Linux or WSL. Needs tauri-cli, Rust's
#                         target x86_64-pc-windows-gnu, MinGW-w64 and NSIS
#   installer.sh linux    a .deb and an .rpm, on Linux
#   installer.sh mac      a .dmg for Apple and Intel chips, on a Mac
# See To build in AGENTS.md.
set -e
[ -f "$HOME/.cargo/env" ] && source "$HOME/.cargo/env"
[ -d "$HOME/taricha-win/bin" ] && export PATH="$HOME/taricha-win/bin:$PATH"
cd "$(dirname "$0")"
# The licence texts of the libraries inside the app go with the installer only,
# so they are made here and are neither in git nor in tauri.conf.json.
for_systems=(x86_64-pc-windows-gnu)
what=(--target x86_64-pc-windows-gnu --bundles nsis)
case "$1" in
  linux) shift; for_systems=(x86_64-unknown-linux-gnu); what=(--bundles deb,rpm) ;;
  mac) shift; for_systems=(aarch64-apple-darwin x86_64-apple-darwin); what=(--target universal-apple-darwin --bundles app,dmg) ;;
esac
python3 notices.py "${for_systems[@]}"
# Without this the program holds the name of the user who built it.
export RUSTFLAGS="--remap-path-prefix=$HOME=~ $RUSTFLAGS"
cd apps/desktop/src-tauri
cargo tauri build "${what[@]}" \
  --config '{"bundle":{"resources":{"../../../../LICENSES/":"licenses/","../../../../LICENSE":"licenses/Taricha.txt"}}}' "$@"
