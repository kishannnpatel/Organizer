#!/usr/bin/env bash
# `npm run dist:mac` : la version à diffuser, pour tous les Mac (puce Apple et Intel).
# Tauri compile l'app universelle ; ce script la signe ensuite « ad hoc » (signature gratuite,
# sans compte Apple) puis refait le dmg. Sans cette signature, un Mac qui a téléchargé l'app la
# dit « endommagée » au lieu de proposer « Ouvrir quand même ».
# Le helper des ventilateurs est déjà signé par scripts/helper.sh, avant que son empreinte soit
# inscrite dans l'app : on signe ici l'app seule (pas de --deep), le helper reste identique.
set -euo pipefail
cd "$(dirname "$0")/.."

ORGANIZER_UNIVERSAL=1 npx tauri build --target universal-apple-darwin

bundle=target/universal-apple-darwin/release/bundle
app="$bundle/macos/Organizer.app"
version="$(node -p 'require("./package.json").version')"
dmg="$bundle/dmg/Organizer_${version}_universal.dmg"

codesign --force --sign - "$app"
codesign --verify --strict --deep "$app"
# L'empreinte inscrite dans l'app doit rester celle du helper réellement embarqué.
cmp "$app/Contents/MacOS/organizer-fan" src-tauri/binaries/organizer-fan-universal-apple-darwin

# Le dmg de Tauri contient l'app d'avant la signature : on le refait (app + raccourci Applications).
staging="$(mktemp -d "${TMPDIR:-/tmp}/organizer-dmg.XXXXXX")"
trap 'rm -r "$staging"' EXIT
ditto "$app" "$staging/Organizer.app"
ln -s /Applications "$staging/Applications"
hdiutil create -quiet -ov -volname Organizer -srcfolder "$staging" -fs HFS+ -format ULFO "$dmg"

bash scripts/verify-dist.sh "$app" "$dmg"
echo "$dmg"
