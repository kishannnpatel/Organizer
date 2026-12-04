#!/usr/bin/env bash
# Vérifie la version à diffuser : `bash scripts/verify-dist.sh [Organizer.app] [Organizer.dmg]`.
# Lancé à la fin de `npm run dist:mac` ; se lance aussi sur l'app installée ou sur un dmg
# téléchargé depuis la Release. Ne modifie rien : lit les fichiers, monte le dmg en lecture
# seule, puis le démonte.
set -euo pipefail
cd "$(dirname "$0")/.."

version="$(node -p 'require("./package.json").version')"
bundle=target/universal-apple-darwin/release/bundle
app="${1:-$bundle/macos/Organizer.app}"
dmg="${2:-$bundle/dmg/Organizer_${version}_universal.dmg}"

fail() { echo "✘ $1" >&2; exit 1; }
ok() { echo "✔ $1"; }

[ -d "$app" ] || fail "app introuvable : $app"
[ -f "$dmg" ] || fail "dmg introuvable : $dmg"

# Une Organizer.app : bonne version, puce Apple et Intel, signature valide (chaque
# architecture), et l'empreinte du helper des ventilateurs inscrite dans l'app.
check_app() {
  local where="$1" shown archs digest count bin
  shown="$(/usr/libexec/PlistBuddy -c 'Print CFBundleShortVersionString' "$where/Contents/Info.plist")"
  [ "$shown" = "$version" ] || fail "$where : version $shown, package.json dit $version"
  for bin in organizer-app organizer-fan; do
    archs=" $(lipo -archs "$where/Contents/MacOS/$bin") "
    case "$archs" in *" arm64 "*) ;; *) fail "$where : $bin sans puce Apple (arm64)" ;; esac
    case "$archs" in *" x86_64 "*) ;; *) fail "$where : $bin sans Intel (x86_64)" ;; esac
  done
  codesign --verify --strict --deep "$where" 2> /dev/null \
    || fail "$where : signature invalide (un Mac qui la télécharge la dirait endommagée)"
  digest="$(shasum -a 256 "$where/Contents/MacOS/organizer-fan" | cut -d' ' -f1)"
  # (grep ne trouvant rien sort en erreur : `|| true`, sinon pipefail arrêterait le script sans message)
  count="$({ LC_ALL=C grep -a -o "$digest" "$where/Contents/MacOS/organizer-app" || true; } | wc -l | tr -d ' ')"
  [ "$count" -ge 2 ] \
    || fail "$where : empreinte du helper absente ($count sur 2), le ventilateur manuel serait refusé"
}

check_app "$app"
ok "app $version : puce Apple et Intel, signée, helper du ventilateur reconnu"

hdiutil verify -quiet "$dmg" || fail "dmg abîmé : $dmg"
size="$(stat -f %z "$dmg")"
[ "$size" -lt 1000000000 ] || fail "dmg de plus de 1 Go ($size octets)"
mo=$(( (size + 500000) / 1000000 ))
grep -q "· $mo Mo ·" site/index.html || fail "site/index.html n'annonce pas « $mo Mo » (taille du dmg)"
grep -q "($mo Mo)" README.md || fail "README.md n'annonce pas « ($mo Mo) » (taille du dmg)"
ok "dmg intact, $mo Mo, taille annoncée juste sur la page et dans le README"

mnt="$(mktemp -d "${TMPDIR:-/tmp}/organizer-verif.XXXXXX")"
trap 'hdiutil detach -quiet "$mnt" 2> /dev/null || true; rmdir "$mnt" 2> /dev/null || true' EXIT
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$mnt" "$dmg"
[ "$(readlink "$mnt/Applications")" = /Applications ] || fail "dmg sans raccourci vers Applications"
[ "$(find "$mnt" -mindepth 1 -maxdepth 1 ! -name '.*' | wc -l | tr -d ' ')" = 2 ] \
  || fail "le dmg doit contenir Organizer.app et le raccourci Applications, rien d'autre"
check_app "$mnt/Organizer.app"
diff -rq "$app" "$mnt/Organizer.app" > /dev/null || fail "l'app du dmg n'est pas celle vérifiée plus haut"
ok "dmg : Organizer.app identique + raccourci Applications"
