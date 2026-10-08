#!/usr/bin/env bash
# `npm run check` : la porte avant tout commit (hook pre-commit) et en CI.
# Définition du kit : cargo fmt --check, cargo clippy -D warnings, cargo test,
# tsc --noEmit, eslint, vitest.
set -euo pipefail
cd "$(dirname "$0")/.."

step() { printf '\n▶ %s\n' "$1"; }

step "cargo fmt --check";  cargo fmt --all --check
step "cargo clippy";       cargo clippy --workspace --all-targets --locked -- -D warnings
step "cargo test";         cargo test --workspace --locked
step "typecheck";          npm run -s typecheck
step "eslint";             npm run -s lint
step "vitest";             npm run -s test
printf '\n✔ check : tout est vert\n'
