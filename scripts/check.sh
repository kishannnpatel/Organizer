#!/usr/bin/env bash
# `npm run check` : la porte avant tout commit (hook pre-commit) et en CI.
# Définition du kit : cargo fmt --check, cargo clippy -D warnings, cargo test,
# tsc --noEmit, eslint, vitest.
set -euo pipefail
cd "$(dirname "$0")/.."

step() { printf '\n▶ %s\n' "$1"; }

step "suppressions et écrasements (THREATS F1, F7)"
# Seul l'exécuteur retire un nom de fichier (fin d'un déplacement par lien dur) ; personne
# ne vide un dossier, n'écrase par renommage ni ne lance « rm ». Les commentaires sont ignorés.
violations=$(grep -rsnE --include='*.rs' \
    'remove_dir_all|remove_file|fs::rename|Command::new\("rm"\)|unlink\(|purge|removeItemAt|emptyTrash' \
    crates/*/src crates/*/build.rs src-tauri/src src-tauri/build.rs \
  | grep -vE '^[^:]+:[0-9]+:[[:space:]]*//' \
  | grep -vE '^crates/core/src/exec\.rs:[0-9]+:.*fs::remove_file\(' || true)
if [ -n "$violations" ]; then
  printf '%s\n' "$violations"
  echo "✘ suppression ou écrasement hors de l'exécuteur (voir docs/THREATS.md F1, F7)"; exit 1
fi
step "cargo fmt --check";  cargo fmt --all --check
step "helper ventilateurs"; bash scripts/helper.sh   # exigé par tauri-build (externalBin)
step "cargo clippy";       cargo clippy --workspace --all-targets --locked -- -D warnings
step "cargo test"
# Sous Linux, la corbeille freedesktop des tests vit dans un dossier temporaire.
xdg_tmp=$(mktemp -d "${TMPDIR:-/tmp}/organizer-xdg.XXXXXX")
trap 'rm -r "$xdg_tmp"' EXIT
XDG_DATA_HOME="$xdg_tmp" cargo test --workspace --locked
step "crash réel (incrément 2)"; cargo test -p organizer-core --locked --features crash-test --test crash
step "banc d'évaluation"; npm run -s eval > /dev/null
step "typecheck";          npm run -s typecheck
step "eslint";             npm run -s lint
step "vitest";             npm run -s test
printf '\n✔ check : tout est vert\n'
