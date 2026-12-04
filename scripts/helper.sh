#!/usr/bin/env bash
# Compile le helper des ventilateurs (crates/fan-helper) et le place là où Tauri l'attend
# (bundle.externalBin) : src-tauri/binaries/organizer-fan-<triplet>. `release` pour le bundle.
# Version pour tous les Mac (`npm run dist:mac`, cible universal-apple-darwin) : le helper est
# compilé pour Apple Silicon et pour Intel, réuni en un seul binaire (lipo), et ce même fichier
# est copié sous les trois noms, pour que l'empreinte inscrite dans l'app (build.rs) soit celle
# du helper réellement embarqué.
set -euo pipefail
cd "$(dirname "$0")/.."
profile="${1:-debug}"
triple="$(rustc -vV | sed -n 's/^host: //p')"
mkdir -p src-tauri/binaries

if [ "$profile" = release ] && { [ "${TAURI_ENV_TARGET_TRIPLE:-}" = universal-apple-darwin ] || [ -n "${ORGANIZER_UNIVERSAL:-}" ]; }; then
  for arch in aarch64-apple-darwin x86_64-apple-darwin; do
    cargo build -q --release --locked -p organizer-fan --target "$arch"
  done
  lipo -create -output target/organizer-fan-universal \
    target/aarch64-apple-darwin/release/organizer-fan \
    target/x86_64-apple-darwin/release/organizer-fan
  # Signature « ad hoc » (sans compte Apple) des deux moitiés, avant que l'empreinte soit
  # calculée : scripts/dist-mac.sh signe ensuite l'app sans retoucher ce fichier.
  codesign --force --sign - --identifier fr.kishanpatel.organizer.fan target/organizer-fan-universal
  for name in universal-apple-darwin aarch64-apple-darwin x86_64-apple-darwin; do
    cp target/organizer-fan-universal "src-tauri/binaries/organizer-fan-$name"
  done
  exit 0
fi

if [ "$profile" = release ]; then
  cargo build -q --release --locked -p organizer-fan
else
  cargo build -q --locked -p organizer-fan
fi
ext=""
case "$triple" in *windows*) ext=".exe" ;; esac
cp "target/$profile/organizer-fan$ext" "src-tauri/binaries/organizer-fan-$triple$ext"
