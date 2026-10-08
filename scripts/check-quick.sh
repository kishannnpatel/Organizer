#!/usr/bin/env bash
# Vérification rapide lancée par le hook PostToolUse après chaque Edit/Write.
# Définition du kit : cargo check && tsc --noEmit.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo check --workspace --quiet
npx --no-install tsc --noEmit
