#!/usr/bin/env bash
# Compile le helper des ventilateurs (crates/fan-helper) et le place là où Tauri l'attend
# (bundle.externalBin) : src-tauri/binaries/organizer-fan-<triplet>. `release` pour le bundle.
set -euo pipefail
cd "$(dirname "$0")/.."
profile="${1:-debug}"
triple="$(rustc -vV | sed -n 's/^host: //p')"
if [ "$profile" = release ]; then
  cargo build -q --release --locked -p organizer-fan
else
  cargo build -q --locked -p organizer-fan
fi
ext=""
case "$triple" in *windows*) ext=".exe" ;; esac
mkdir -p src-tauri/binaries
cp "target/$profile/organizer-fan$ext" "src-tauri/binaries/organizer-fan-$triple$ext"
