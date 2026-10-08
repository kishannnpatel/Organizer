#!/usr/bin/env bash
# Vérification rapide lancée par le hook PostToolUse après chaque Edit/Write.
# Définition du kit : cargo check && tsc --noEmit.
# Chaque étape ne tourne que si la partie correspondante existe (phase 0 : aucun code).
set -euo pipefail
cd "$(dirname "$0")/.."

ran=0
if [ -f src-tauri/Cargo.toml ]; then
  cargo check --quiet --manifest-path src-tauri/Cargo.toml
  ran=1
fi
if [ -f tsconfig.json ]; then
  npx --no-install tsc --noEmit
  ran=1
fi
if [ "$ran" -eq 0 ]; then
  echo "check:quick : aucun code Rust ni TypeScript pour l'instant, rien à vérifier." >&2
fi
