# Notes de recherche — phase 0 (matière première pour PLAN.md et THREATS.md)

Vérifié le 2026-10-08. Ce fichier n'est pas le plan : il rassemble les faits sourcés
qui serviront à écrire `docs/PLAN.md` et `docs/THREATS.md`. Tout ce qui n'est pas
sourcé ici est « à vérifier ».

## Dépendances Rust vérifiées sur crates.io (version, dernière publication, licence)

| Crate | Version | Publiée | Licence | Usage prévu |
|---|---|---|---|---|
| tauri | 2.12.1 | 2026-10-01 | Apache-2.0 OR MIT | coquille de l'app |
| tauri-plugin-notification / -dialog / -shell | 2.5.1 / 2.8.1 / 2.4.1 | 2026-10 | Apache-2.0 OR MIT | notifications, dialogues |
| notify / notify-debouncer-full | 8.2.0 / 0.7.0 | 2026-08 / 2026-05 | CC0-1.0 / MIT OR Apache-2.0 | surveillance (rafales) |
| trash | 5.2.9 | 2026-09-13 | MIT | corbeille (voir limite macOS) |
| sysinfo | 0.39.6 | 2026-07-09 | MIT | charge CPU/mémoire, top processus |
| rmcp (SDK MCP officiel) | 3.5.1 | 2026-10-05 | Apache-2.0 | serveur MCP |
| fastembed | 7.1.1 | 2026-10-07 | Apache-2.0 | embeddings locaux (multilingual-e5-small, paraphrase-multilingual-MiniLM-L12-v2) |
| ort | 2.0.0-rc.13 | 2026-07-28 | MIT OR Apache-2.0 | runtime ONNX (via fastembed) — encore en RC |
| kamadak-exif | 0.6.1 | 2024-11-06 | BSD-2-Clause | date de prise de vue — peu active, à surveiller |
| zip | 8.6.0 | 2026-08-11 | MIT | archivage |
| blake3 | 1.8.7 | 2026-08-20 | CC0/Apache-2.0 | hash doublons |
| rusqlite / sqlite-vec | 0.40.2 / 0.1.9 | 2026-08 / 2026-05 | MIT / MIT-Apache | journal, exemples, index vectoriel |
| jsonschema / schemars | 0.58.6 / 1.2.2 | 2026-10 / 2026-07 | MIT | validation des réponses LLM |
| reqwest | 0.13.5 | 2026-09-08 | MIT OR Apache-2.0 | appels Ollama / Claude |
| starship-battery | 0.12.0 | 2026-09-27 | ISC | batterie (la crate `battery` est abandonnée depuis 2020) |
| iban_validate / luhn | 5.0.1 / 1.0.2 | 2024-10 / 2026-10 | MIT-Apache / MIT | documents sensibles |
| objc2 / objc2-foundation | 0.6.5 / 0.3.2 | 2026-10 / 2025-10 | MIT | Spotlight, corbeille macOS |
| io-kit-sys | 0.5.0 | 2025-10-31 | MIT OR Apache-2.0 | accès SMC (IOKit) |
| swift-rs | 1.0.8 | 2026-08-20 | MIT OR Apache-2.0 | pont vers Foundation Models (Swift) |
| keyring / age | 4.2.0 / 0.12.1 | 2026 | MIT OR Apache-2.0 | clé + chiffrement du dossier protégé et de l'index |
| zbus | 5.19.0 | 2026-08 | MIT | Linux (D-Bus, polkit) |
| windows / wmi | 0.62.2 / 0.18.4 | 2025-10 / 2026-03 | MIT OR Apache-2.0 | Windows |
| tempfile, proptest, insta, clap, walkdir, ignore, xattr, filetime, rand_chacha, tokio, thiserror, tracing, time, uuid | — | toutes publiées en 2024-2026 | MIT/Apache | utilitaires, tests, CLI, générateur à graine |

**À NE PAS utiliser :** `smc` (0.2.4, 2023, WTFPL) et `macsmc` (0.1.7, 2020) — abandonnées. On écrit notre propre accès SMC
via `io-kit-sys`, comme le fait MacFanControl.

## Paquets npm vérifiés

@tauri-apps/cli et @tauri-apps/api 2.12.1, @tauri-apps/plugin-notification 2.5.1, typescript 7.0.2,
vite 8.3.4, vitest 5.0.3, @playwright/test 1.64.0, eslint 10.12.0, typescript-eslint 8.71.1,
svelte 5.57.2 (toutes MIT ou Apache-2.0, publiées en 2026).
**Question ouverte :** compatibilité de typescript-eslint 8.x avec TypeScript 7 (portage en Go) — à vérifier à l'installation.

## Faits système sourcés

### Tests de bout en bout
- `tauri-driver` (WebDriver) : **Windows et Linux seulement, pas macOS** (pas de pilote WKWebView).
  Source : https://v2.tauri.app/develop/tests/webdriver/ ; demande ouverte tauri-apps/tauri#7068.
  ⇒ sur macOS, Playwright ne teste que l'interface servie par Vite, avec les commandes Tauri mockées. Les vrais parcours E2E tournent dans la CI Linux.

### Date de dernière ouverture
- macOS : `kMDItemLastUsedDate` (Spotlight). **Pas fiable à 100 %** : pas mis à jour pour certains fichiers mis en quarantaine
  (téléchargés), ni pour les fichiers jamais ouverts. Sources : https://developer.apple.com/forums/thread/20639 ,
  https://developer.apple.com/library/content/documentation/CoreServices/Reference/MetadataAttributesRef/Reference/CommonAttrs.html
  ⇒ le kit dit « fiable » : à nuancer en « partiel », avec repli affiché.
- Windows : depuis la 1803, `NtfsDisableLastAccessUpdate` = 0x80000003 par défaut sur les gros volumes (géré par le système, mises à jour désactivées)
  ⇒ partiel. Sources : https://github.com/MicrosoftDocs/windowsserverdocs/blob/main/WindowsServerDocs/administration/windows-commands/fsutil-behavior.md ,
  https://winaero.com/disable-ntfs-last-access-time-updates-in-windows-10
- Linux : atime en `relatime` + `~/.local/share/recently-used.xbel` (spec Desktop Bookmark, GTK) quand il existe ⇒ partiel.
  Source : https://lists.freedesktop.org/archives/xdg/2006-March/006299.html

### Site d'origine d'un téléchargement
- macOS : `kMDItemWhereFroms` (doc CommonAttrs ci-dessus) ⇒ supporté.
- Windows : flux ADS `Zone.Identifier` (`ZoneId`, `HostUrl`, `ReferrerUrl`) ⇒ supporté.
  Source : https://www.digital-detective.net/forensic-analysis-of-zone-identifier-stream/
- Linux : xattr `user.xdg.origin.url`, mais **Chrome a abandonné son écriture** (fuite d'URL, 2019) et le bug Firefox est toujours ouvert ⇒ quasi impossible.
  Sources : https://openwall.com/lists/oss-security/2019/01/01/1 , https://bugzilla.mozilla.org/show_bug.cgi?id=665531

### Corbeille
- Crate `trash` : `delete` sur les 3 OS. `list` et `restore_all` (module `os_limited`) seulement sur **Windows et Linux (freedesktop)**, pas sur macOS.
  Sur macOS, la méthode NSFileManager n'affiche pas toujours « Remettre » ; la méthode Finder passe par osascript (permissions + son).
  Source : code de la crate, src/lib.rs (cfg os_limited) et src/macos/mod.rs.
  ⇒ adaptateur macOS maison : `-[NSFileManager trashItemAtURL:resultingItemURL:error:]` via objc2-foundation, en enregistrant
  `resultingItemURL` dans le journal pour pouvoir annuler.

### Températures
- Linux : `/sys/class/hwmon/hwmonX/tempY_input` en **millidegrés Celsius**, `tempY_label` ; lecture pour tous, écriture root.
  Source : https://raw.githubusercontent.com/torvalds/linux/master/Documentation/ABI/testing/sysfs-class-hwmon , https://docs.kernel.org/hwmon/sysfs-interface.html
- macOS Apple Silicon : IOHIDEventSystemClient (API **privée**), noms bruts (« PMU tdie3 ») ; les clés SMC de température changent
  à chaque génération de puce (Stats maintient des tables par puce). Sources : https://github.com/exelban/stats ,
  https://chromium.googlesource.com/chromium/src/+/e9b1018/components/power_metrics/m1_sensors_mac.h ⇒ partiel, « à vérifier sur matériel réel ».
- Windows : pas d'API standard fiable. LibreHardwareMonitor passe maintenant par PawnIO (voir ventilateurs) ⇒ partiel.

### Ventilateurs
- macOS (SMC via IOKit) : `FNum` (ui8), `F0Ac` / `F0Tg` / `F0Mn` / `F0Mx` (flt sur Apple Silicon, fpe2 sur Intel), `F0Md` (ui8 : 0 auto, 1 manuel, 3 système).
  Intel : `FS!` (masque). M1/M2 : écriture directe. **M3/M4** : `Ftst=1`, attente d'environ 3 s, puis écriture du mode (sinon erreur 0x82).
  **M5** : clé `F0md` en minuscule, `Ftst` absent, non testé. Lecture sans droits, **écriture root** (imposée par le firmware). `Ftst` est remis à zéro à la veille.
  Sources : https://github.com/raminsharifi/MacFanControl (MIT, Rust) et ses crédits (exelban/stats, agoodkind/macos-smc-fan, hholtmann/smcFanControl).
  ⇒ tout est marqué « expérimental » tant que ce n'est pas testé sur ton Mac.
- Linux hwmon : `pwmY` (0-255, 255 = 100 %), `pwmY_enable` (**0 = pas de contrôle, soit pleine vitesse ; 1 = manuel ; 2 et plus = automatique, valeur propre à la puce**),
  `fanY_input` (tr/min), `fanY_min`. Écriture root. ⇒ « rendre la main » = **réécrire la valeur d'origine de pwmY_enable, sauvegardée avant**, jamais 0.
  ThinkPad : `thinkpad_acpi fan_control=1` + `/proc/acpi/ibm/fan` (`level auto`, `watchdog 1-120` s, un vrai garde-fou matériel).
  Sources : sysfs-class-hwmon ci-dessus, https://www.thinkwiki.org/wiki/How_to_control_fan_speed
- Windows : WinRing0 = CVE-2020-14979 (lecture et écriture mémoire arbitraires, élévation en SYSTEM), signalé par Defender depuis mars 2025.
  Remplaçant : PawnIO (modules signés), utilisé par FanControl ≥ v238 et OpenRGB.
  Sources : https://www.neowin.net/news/windows-1110-is-flagging-winring0-on-your-pc-monitoring-fan-control-apps-heres-why/ ,
  https://gitlab.com/CalcProgrammer1/OpenRGB/-/merge_requests/2885
  ⇒ **lecture seule par défaut** ; contrôle seulement via PawnIO, à évaluer, jamais WinRing0.
- Conception du helper : un `Drop` ne s'exécute pas sur SIGKILL ⇒ le helper doit avoir un **chien de garde** : sans battement de cœur
  de l'app pendant N secondes, il rend la main au mode automatique.

### Helper privilégié macOS
- `SMAppService.daemon()` + XPC ; `setCodeSigningRequirement` côté client et `setConnectionCodeSigningRequirement` sur le listener
  (messages non conformes rejetés). Il y a des signalements de bugs avec SMAppService ⇒ à vérifier.
  Sources : https://developer.apple.com/forums/thread/733046 , https://developer.apple.com/forums/thread/760287

### Batterie
- Windows : `BATTERY_INFORMATION` (DesignedCapacity, FullChargedCapacity, CycleCount), WMI `root\WMI` BatteryStaticData / BatteryFullChargedCapacity.
  Source : https://learn.microsoft.com/en-us/windows/win32/power/battery-information-str
- macOS et Linux : via starship-battery (IOKit AppleSmartBattery / `/sys/class/power_supply`) — à vérifier quels champs donnent le nombre de cycles.

### IA
- Foundation Models : Swift uniquement, macOS 26+, Apple Silicon, Apple Intelligence activé ⇒ pont swift-rs. Source : documentation Apple / WWDC25.
- Claude : **pas de SDK Rust officiel** (SDK officiels : Python, TS, Java, Go, Ruby, C#, PHP) ⇒ HTTP direct avec reqwest sur `POST /v1/messages`.
  Sortie JSON contrainte : `output_config: { format: {...} }` (l'ancien `output_format` est déprécié). Modèle par défaut recommandé : `claude-opus-5-5` ;
  un modèle moins cher (`claude-haiku-4-5`, `claude-sonnet-5-5`) reste un choix de l'utilisateur, à départager avec `npm run eval`.
- Embeddings : fastembed télécharge le modèle depuis Hugging Face au premier lancement ⇒ **conflit avec « aucune requête réseau »**
  (features/recherche.feature). À trancher : modèle embarqué dans l'app, ou téléchargement unique avec consentement explicite.

### Dossiers cloud
- macOS : fournisseurs File Provider sous `~/Library/CloudStorage`, iCloud sous `~/Library/Mobile Documents/com~apple~CloudDocs`.
  **Si « Bureau et Documents dans iCloud » est activé, ~/Desktop et ~/Documents sont eux-mêmes synchronisés** ⇒ la politique
  « dossier cloud en synchro → aucune action » bloquerait les dossiers suivis par défaut. **Question ouverte majeure.**
  Sources : https://tidbits.com/2023/03/10/apples-file-provider-forces-mac-cloud-storage-changes/ , https://support.apple.com/en-ng/109344

## Reste à faire pour finir la phase 0
1. Rédiger `docs/PLAN.md` (les 9 points du prompt de lancement) à partir de ces notes.
2. Rédiger `docs/THREATS.md` (helper, injection via noms et contenus, MCP, documents sensibles).
3. Direction de design via le skill anti-slop-design (contexte, genre, thème).
4. Puis s'arrêter pour validation.
