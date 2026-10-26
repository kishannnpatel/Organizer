# PLAN — Organisateur IA multiplateforme (phase 0)

Statut : **validé le 2026-10-08**, avec les recommandations retenues pour Q1 (blocage des
seuls fichiers en cours de transfert), Q2 (modèle d'embeddings embarqué) et Q3 (`age`). Les faits techniques et leurs sources sont
détaillés dans `docs/RECHERCHE-PHASE0.md`. Ce plan les cite par section (« R§… »).
Le modèle de menaces est dans `docs/THREATS.md`.

Légende utilisée partout : ✅ supporté · 🟡 partiel · ❌ impossible · 🧪 expérimental
(pas encore vérifié sur une vraie machine) · ❓ à vérifier sur matériel réel.

---

## 1. Architecture

### 1.1 Découpage

```
organizer/
├── crates/
│   ├── core/          # Rust pur, AUCUNE dépendance OS : modèle, plan, politiques,
│   │                  # cascade, journal, autonomie, éval. Déclare les traits.
│   ├── os/            # Implémentations des traits, une par OS (cfg macos/linux/windows)
│   │                  # FileMeta · Trash · Watcher · Sensors · Fans(client) · CloudSync
│   ├── llm/           # trait Llm + adaptateurs Ollama / Claude / Foundation Models
│   ├── store/         # SQLite (journal, exemples, autonomie, index vectoriel chiffré)
│   ├── cli/           # binaire `organizer` (clap) — mêmes appels que l'app
│   ├── mcp/           # binaire `organizer-mcp` (rmcp, transport stdio) — lecture + plans
│   ├── demo/          # générateur de « faux PC en désordre » à graine fixe + vérité terrain
│   └── fan-helper/    # binaire privilégié, minuscule, sans dépendance au reste
├── src-tauri/         # coquille Tauri v2 : commandes = fines façades sur core
├── ui/                # Svelte 5 + TypeScript (Vite)
├── eval/              # jeux générés (ignorés par git) + results/ (versionnés)
├── features/          # Gherkin (source de vérité des comportements)
└── docs/
```

**Choix du framework d'interface : Svelte 5.** Compilé, sans runtime lourd, réactivité
native, et Vite est l'outil par défaut de Tauri. Les alternatives vérifiées (solid-js 1.9,
lit 3.3) conviennent aussi. Svelte l'emporte parce qu'il produit le moins de code à
maintenir pour des écrans faits de listes et de formulaires.

### 1.2 Traits (le cœur ne connaît aucun OS)

| Trait | Rôle | Impl. macOS | Impl. Linux | Impl. Windows |
|---|---|---|---|---|
| `FileMeta` | dates (dernière ouverture + **fiabilité**), origine du téléchargement, type | Spotlight `kMDItemLastUsedDate`, `kMDItemWhereFroms` (objc2) | atime + `recently-used.xbel` ; xattr `user.xdg.origin.url` si présent | horodatages NTFS + ADS `Zone.Identifier` |
| `Trash` | mise à la corbeille **avec retour de l'emplacement final** (pour annuler) | `NSFileManager trashItemAtURL:resultingItemURL:` (objc2-foundation) | crate `trash` (freedesktop) | crate `trash` (Shell) |
| `Watcher` | arrivées de fichiers | `notify` (FSEvents) | `notify` (inotify) | `notify` (ReadDirectoryChangesW) |
| `CloudSync` | dossier synchronisé ? | `~/Library/CloudStorage`, `~/Library/Mobile Documents`, clés `NSURLUbiquitousItem*` ❓ | chemins connus (Dropbox, Nextcloud…) | attribut « cloud files » ❓ |
| `Sensors` | températures, batterie, disque | IOHID (API privée) + SMC + IOKit batterie | hwmon + `/sys/class/power_supply` | PawnIO/LHM ❓ + `BATTERY_INFORMATION` |
| `Fans` | lecture ; écriture **uniquement via le helper** | SMC | hwmon `pwmY` / thinkpad_acpi | lecture seule |
| `Llm` | proposer (JSON) | Foundation Models (swift-rs), Ollama, Claude | Ollama, Claude | Ollama, Claude |

Chaque trait a une implémentation par OS **et** une implémentation de test. Seuls les
traits matériels (`Sensors`, `Fans`) et `Llm` sont mockés. Les traits fichiers sont
testés pour de vrai dans des dossiers temporaires (voir §5, règle de test).

### 1.3 Le chemin d'une action (non contournable par construction)

```
source (UI | règle | CLI | MCP)
   → Proposal                       (core::plan)       — n'importe qui peut en créer
   → policy::check(Proposal, Ctx)   (core::policy)     — SEUL constructeur d'ApprovedAction
   → ApprovedAction                 (type opaque, constructeur privé au module policy)
   → Executor::apply(ApprovedAction) (core::exec)      — n'accepte QUE ce type
   → Journal (écriture AVANT l'action, confirmation APRÈS)
```

L'exécuteur ne prend pas de chemin brut : il ne prend qu'un `ApprovedAction`. Ce type
ne peut être construit que dans `core::policy`. Contourner les politiques ne compile donc
pas. MCP n'a pas accès à `Executor` du tout : la crate `mcp` ne dépend pas de `core::exec`,
et c'est vérifié par un test sur le graphe des dépendances (`cargo metadata`).

### 1.4 Droits, par OS et par composant

| Composant | macOS | Linux | Windows |
|---|---|---|---|
| App (Tauri) | utilisateur ; **Accès complet au disque** accordé à la main (pour Spotlight et les dossiers protégés par TCC) | utilisateur | utilisateur |
| `organizer` (CLI) | utilisateur ; hérite des droits TCC du terminal | utilisateur | utilisateur |
| `organizer-mcp` | utilisateur, lancé par le client MCP ; **aucune écriture de fichiers utilisateur** | idem | idem |
| `fan-helper` | **root**, daemon `SMAppService` ; XPC avec exigence de signature des deux côtés | **root**, service systemd ; D-Bus + polkit, vérification de l'appelant | non livré tant que PawnIO n'est pas évalué (§2.4) |
| Ollama (externe) | utilisateur, `localhost:11434` | idem | idem |

Le helper n'accepte que trois commandes : `read_sensors`, `set_fan(id, rpm)` (bornée par
min/max lus dans le matériel) et `release(id)`. Il a un **chien de garde** : sans
battement de cœur de l'app pendant 5 s, il rend la main au mode automatique (R§Ventilateurs ;
un `Drop` ne s'exécute pas sur SIGKILL).

---

## 2. Compatibilité par OS

### 2.1 Fichiers

| Fonction | macOS | Linux | Windows | Raison / source |
|---|---|---|---|---|
| Aperçu, journal, annulation, conflits « (2) » | ✅ | ✅ | ✅ | pur Rust (`std::fs`) |
| Déplacement entre volumes | ✅ | ✅ | ✅ | copie → vérification blake3 → fsync → suppression de l'original |
| Corbeille native | ✅ | ✅ | ✅ | R§Corbeille |
| Annuler une mise à la corbeille | ✅ (via `resultingItemURL`) | ✅ (`trash::os_limited::restore_all`) | ✅ (idem) | la crate `trash` ne sait pas restaurer sur macOS ⇒ adaptateur maison |
| Date de dernière ouverture | 🟡 | 🟡 | 🟡 | macOS : Spotlight pas mis à jour pour certains fichiers en quarantaine ; Linux : `relatime` + xbel ; Windows : mises à jour désactivées par défaut depuis la 1803 (R§Date). **Le kit disait « fiable » pour macOS : corrigé en partiel.** Le repli sur la date de modification est affiché pour chaque élément. |
| Site d'origine d'un téléchargement | ✅ `kMDItemWhereFroms` | ❌ en pratique (Chrome n'écrit plus le xattr, Firefox ne l'a jamais fait) | ✅ `Zone.Identifier` | R§Origine |
| Date EXIF, paires RAW + JPEG | ✅ | ✅ | ✅ | kamadak-exif (pur Rust) |
| Détection des dossiers cloud synchronisés | 🟡 ❓ | 🟡 | 🟡 ❓ | voir la question ouverte Q1 |
| Notifications avec actions | ✅ | 🟡 (dépend du serveur de notifications) | ✅ | tauri-plugin-notification ❓ (boutons d'action à vérifier par OS) |

### 2.2 IA

| Fonction | macOS | Linux | Windows |
|---|---|---|---|
| Embeddings locaux (fastembed / ONNX) | ✅ | ✅ | ✅ |
| LLM local Foundation Models | 🟡 macOS 26+, Apple Silicon, Apple Intelligence activé | ❌ | ❌ |
| LLM local Ollama | ✅ si installé | ✅ si installé | ✅ si installé |
| Claude (cloud, opt-in) | ✅ | ✅ | ✅ |

### 2.3 Santé (lecture seule)

| Fonction | Mac Intel | Mac Apple Silicon | Linux | Windows |
|---|---|---|---|---|
| Températures | ✅ SMC (clés à confirmer par modèle ❓) | 🟡 IOHID privé + SMC, noms à cartographier par génération de puce ❓ | ✅ si un pilote hwmon les expose | 🟡 ❓ (PawnIO/LHM) |
| Batterie : santé, cycles | ✅ IOKit ❓ (champs exacts à confirmer) | ✅ idem | ✅ `power_supply` (si le pilote expose `cycle_count`) | ✅ `BATTERY_INFORMATION` |
| SMART / NVMe | 🟡 (IOKit limité ; smartctl si installé) ❓ | 🟡 idem | 🟡 smartctl si installé | 🟡 idem |
| Charge CPU/mémoire, top processus | ✅ sysinfo | ✅ | ✅ | ✅ |

### 2.4 Ventilateurs

| Machine | Lecture | Pilotage | Raison |
|---|---|---|---|
| Mac Intel avec ventilateur | ✅ | 🧪 SMC `F0Md`/`FS!` + `F0Tg`, root | R§Ventilateurs, non testé ici |
| Mac M1/M2 avec ventilateur | ✅ | 🧪 écriture directe `F0Md=1` + `F0Tg`, root | idem |
| Mac M3/M4 avec ventilateur | ✅ | 🧪 `Ftst=1`, attente ~3 s, puis mode ; `Ftst` remis à zéro à la veille ⇒ reprise au réveil | idem |
| Mac M5 | ✅ ❓ | 🧪❓ clé `F0md`, pas de `Ftst`, aucune source testée | idem |
| MacBook Air Apple Silicon | — | ❌ 0 ventilateur | message + lien vers Santé |
| Linux, carte mère avec `pwmY` | ✅ | 🧪 `pwmY_enable=1` + `pwmY` ; retour = **valeur d'origine** de `pwmY_enable` | ABI hwmon |
| ThinkPad (thinkpad_acpi) | ✅ | 🧪 seulement si `fan_control=1` ; utilise le `watchdog` matériel | thinkwiki |
| Autres portables Linux | ✅ si exposé | ❌ le plus souvent | pas d'interface d'écriture |
| Windows | 🟡 ❓ | ❌ par défaut | WinRing0 = CVE-2020-14979 ; PawnIO à évaluer, jamais WinRing0 |

---

## 3. Capteurs et ventilateurs — API exactes

Toutes les sources sont dans R§Températures et R§Ventilateurs. Rien n'est inventé ; ce
qui n'est pas confirmé porte ❓.

- **macOS SMC** : service IOKit `AppleSMC`, protocole par structure de 80 octets
  (référence : hholtmann/smcFanControl, MacFanControl en Rust).
  - Clés ventilateurs : `FNum` (ui8), `F<n>Ac`, `F<n>Tg`, `F<n>Mn`, `F<n>Mx` (flt sur Apple
    Silicon, fpe2 sur Intel), `F<n>Md` (ui8 : 0 auto, 1 manuel, 3 système), `Ftst` (M1–M4).
  - Écriture : root, imposée par le firmware.
  - Clés de température : changent à chaque génération ⇒ la table est versionnée par puce,
    les clés inconnues sont affichées « capteur non identifié » avec leur code brut,
    jamais renommées au hasard ❓.
- **macOS IOHID** : `IOHIDEventSystemClient`, page `0xff00` / usage 5 — **API privée**.
  Acceptable hors App Store (§3.12 du SPEC) ; isolée derrière `Sensors` et marquée 🧪.
- **Linux hwmon** (ABI `sysfs-class-hwmon`) :
  - `tempY_input` en millidegrés Celsius, `tempY_label` pour le nom ;
  - `fanY_input` en tr/min, `fanY_min` ;
  - `pwmY` de 0 à 255 ; `pwmY_enable` : 0 = pleine vitesse, 1 = manuel, 2 et plus = automatique (propre à la puce) ;
  - tous les attributs sont optionnels : on ne lit que ce qui existe.
  - ThinkPad : `/proc/acpi/ibm/fan` (`level auto|0-7|full-speed`, `watchdog 1-120`).
- **Windows** : batterie via `IOCTL_BATTERY_QUERY_INFORMATION` / WMI `root\WMI`. Températures
  et ventilateurs : PawnIO (modules signés) à évaluer en fin de projet ❓.

**Garde-fous ventilateurs, testés sur le trait mocké :**
- consigne bornée à `[min, max]` lus dans le matériel (scénario « 500 → 1200 ») ;
- retour au mode automatique à la fermeture, sur panique (`Drop`), sur absence de battement
  de cœur (chien de garde du helper), à la veille, et au-delà du seuil de température ;
- au démarrage, le helper remet tout en automatique avant d'accepter quoi que ce soit.

---

## 4. Stratégie de classement

### 4.1 La cascade (§3.13)

1. **Règles** (core, déterministe) : extension et type MIME, capture d'écran (nom système
   et métadonnées), installeurs, origine du téléchargement, EXIF, règles de l'utilisateur
   et des packs. Confiance = haute si une règle correspond exactement.
2. **Embeddings** (`fastembed`, modèle `multilingual-e5-small`, **embarqué dans l'app**, pas
   téléchargé au premier lancement — voir Q2). Texte encodé : nom normalisé + dossier
   d'origine + extension + mois. Comparaison avec les fichiers **rangés par l'utilisateur**
   et les corrections (§3.16). Proposition si les k = 5 voisins les plus proches sont au
   moins 4 sur 5 dans le même dossier **et** si la similarité dépasse le seuil calibré par
   l'éval.
3. **LLM** : seulement pour le reste. La réponse est contrainte deux fois :
   - côté API : `output_config.format` pour Claude ; `format` en schéma JSON pour Ollama
     (https://ollama.com/blog/structured-outputs ❓ à revérifier à l'implémentation) ;
     `@Generable` pour Foundation Models ;
   - côté app : validation `jsonschema` **toujours**, même si l'API garantit déjà le format.
   La destination est une **énumération** des dossiers existants, plus un champ
   `new_folder` explicite. Une réponse invalide donne « à classer à la main » (scénario Gherkin).

Pas de SDK Rust officiel pour Claude ⇒ HTTP direct avec `reqwest`. Le modèle par défaut
reste un réglage : `claude-opus-5-5` par défaut ; un modèle moins cher (`claude-haiku-4-5`)
ne s'adopte que si `npm run eval` le valide (pas de baisse de précision, zéro action
dangereuse).

### 4.2 Ce qui part vers l'IA, et quand

| Donnée | Règles | Embeddings (local) | LLM local | LLM cloud (Claude) |
|---|---|---|---|---|
| nom, extension, taille, dates, type | ✅ | ✅ | ✅ | ✅ si le cloud est activé |
| chemin complet | ✅ | dossier parent seulement | dossier parent seulement | dossier parent seulement, `$HOME` remplacé par `~` |
| site d'origine | ✅ | domaine seulement | domaine seulement | domaine seulement |
| contenu texte | — | si l'option est activée | si l'option est activée | si l'option est activée **et** document non sensible **et** consentement par dossier |
| document détecté sensible (§3.19) | ✅ | ✅ (local) | ✅ (local) | **jamais**, ni le nom complet |
| exemples de corrections (§3.16) | — | ✅ | ✅ les 5 plus proches | ✅ les 5 plus proches, mêmes filtres |

Chaque appel cloud est journalisé (horodatage, nombre de tokens, identifiant de fichier,
jamais le contenu). La page « Pourquoi ? » montre exactement ce qui a été envoyé.

### 4.3 Calibration de la confiance (§3.14)

L'éval produit, par étage, une courbe précision / score brut. Les seuils haute / moyenne /
basse sont choisis pour que la précision mesurée dépasse respectivement 98 % / 90 % sur le
jeu de démo. Ce sont des **objectifs à mesurer**, pas des chiffres affichés : l'interface
n'affiche que le niveau calculé.

---

## 5. Incréments

**Règle de test commune :** les tests fichiers utilisent `tempfile`. Pour la corbeille sous
Linux, `XDG_DATA_HOME` pointe vers un dossier temporaire (la corbeille freedesktop le
respecte) : c'est un vrai test, sans mock. Sous macOS et Windows, les tests de vraie
corbeille ne tournent qu'en CI (machines jetables), avec `#[ignore]` en local. Tout le
reste passe par l'adaptateur réel sur fichiers temporaires.

Ordre imposé par le kit. Chaque incrément = `/increment N`. Les incréments marqués
**[mac]** livrent l'adaptateur macOS ; les adaptateurs Linux puis Windows viennent dans
les blocs L et W. Le cœur, lui, est testé dès le début sur les trois OS en CI.

| # | Incrément | Test qui le valide |
|---|---|---|
| 0 | Squelette : workspace Cargo, Tauri + Svelte, `npm run check`, `check:quick`, CI GitHub Actions (macOS, Ubuntu, Windows), hook git pre-commit | `npm run check` vert sur les 3 OS ; un test de fumée par crate |
| 1 | Scan + dossiers interdits (§3.11, les 3 listes, testées sur des chemins simulés) + **plan / aperçu** sans effet | organisateur : « Rien ne bouge sans validation », « Dossiers interdits » |
| 2 | Exécuteur + journal avec écriture avant action + annulation + conflits « (2) » (y compris deux fichiers de l'aperçu vers la même destination, comparés selon la casse et la forme Unicode du système de fichiers) + revérification de l'identité de la source (dev+inode, taille) et de la destination juste avant d'agir (THREATS F2) + reprise après crash | « Annuler un rangement », « Pas d'écrasement » ; test « crash au milieu » (processus tué entre deux déplacements → reprise cohérente) |
| 3 | Corbeille [mac] + archivage vérifié (zip relu entrée par entrée, hash identiques, original mis à la corbeille ensuite) | nettoyage : « corbeille native », « Archiver sans perte » |
| 4 | **Politiques** (+ adaptateur `CloudSync` macOS, Q1 ; comparaison NFC/NFD des chemins dans `forbidden`) : `ApprovedAction` opaque, 5 politiques de sécurité, politiques utilisateur additives, refus avec raison | politiques : « fichier récent », « CLI respecte » (au niveau core) ; proptest « aucun chemin vers l'exécuteur sans approbation » ; test de compilation qui doit échouer (trybuild ❓ ou test de doc `compile_fail`) |
| 5 | Générateur de faux PC (graine, quelques centaines de fichiers, vérité terrain, fichiers piégés, faux documents sensibles, dépôt git, node_modules) + `npm run eval` + `eval/results/` | evaluation : « reproductible », « Zéro action dangereuse », « Régression bloquée » |
| 6 | Étage 1 : règles, EXIF, RAW + JPEG, doublons (blake3), règles utilisateur + simulation | decision : « Une règle suffit » ; organisateur : « RAW et JPEG » ; regles.feature |
| 7 | Étage 2 : embeddings locaux + index des fichiers rangés par l'utilisateur | decision : « ressemblance avec mes rangements » |
| 8 | Étage 3 : trait `Llm` (Ollama, Claude, Foundation Models [mac]), schéma, délimitation des données non fiables | decision : « Réponse du LLM invalide » ; injection.feature (LLM mocké **et** passe d'éval réelle si un LLM est disponible) |
| 9 | « Pourquoi ? » + confiance calibrée par l'éval | decision : « Confiance basse jamais exécutée seule » |
| 10 | Interface v1 (consentement lié à la liste affichée, pour qu'un lot ne puisse pas être découpé pour éviter la seconde confirmation ; `PolicyContext` câblé avec les vraies règles et `NativeCloud` ; journal placé dans le dossier de données de l'app, jamais sous une racine organisée) : aperçu modifiable, Appliquer, Annuler, Pourquoi, répartition mesurée par étage | Vitest (composants) + Playwright (UI servie par Vite, commandes Tauri mockées) ; slop test du skill |
| 11 | Surveillance [mac] : notify + debouncer, `.download` / `.crdownload` / `.part` / `.partial` ignorés, rafales regroupées, notifications | nouveaux-fichiers.feature |
| 12 | Apprentissage des corrections (exemples consultables, modifiables, effaçables, exportables) | test : corriger puis reclasser → nouvelle proposition (étage embeddings) |
| 13 | Autonomie progressive (0 / 1 / 2, promotion proposée, rétrogradation, corbeille bloquée au niveau 0) | autonomie.feature |
| 14 | Dossiers oubliés [mac] : `FileMeta` avec fiabilité, seuils, revue, seconde confirmation (50 éléments / 5 Go) | nettoyage.feature (« vieux dossier encore utilisé », « fiabilité affichée », « photos jamais à la corbeille », « confirmation renforcée ») |
| 15 | Documents sensibles : IBAN (iban_validate), cartes (Luhn), secrets (motifs de clés connues) ; dossier protégé chiffré (`age`, clé dans le trousseau via `keyring`) ; OCR reporté | sensible.feature |
| 16 | Espace disque : carte proportionnelle, classements, nettoyages sûrs (via politiques + corbeille) | test : tailles affichées = tailles mesurées sur le dossier temporaire |
| 17 | Recherche : index sqlite-vec dans une base chiffrée (SQLCipher via rusqlite ❓ compatibilité avec sqlite-vec à vérifier), mise à jour par le watcher | recherche.feature (« par le sens » ; « pas de réseau » vérifié en coupant le réseau du processus de test ❓ méthode par OS) |
| 18 | CLI `organizer` : plan / apply / undo / search / forgotten / health / eval | politiques : « La CLI respecte les politiques » (plan.json modifié à la main) |
| 19 | Serveur MCP `organizer-mcp` (l'origine `Mcp` est fixée par le serveur lui-même, jamais par le client ; test sur le graphe des dépendances) (rmcp, stdio) : search, plan, forgotten, health ; les plans arrivent dans une « boîte de réception » de l'app | mcp.feature ; test sur le graphe des dépendances (pas d'accès à l'exécuteur) |
| 20 | Packs de règles (Étudiant, Photographe, Développeur), import avec simulation, refus des packs dangereux | politiques : « Un pack ne peut pas retirer une politique » |
| 21 | Bilan mensuel calculé | test : chiffres du bilan = agrégats recalculés depuis le journal |
| 22 | Santé [mac] : températures, batterie, disque, charge (lecture seule) | sante.feature (trait `Sensors` mocké) + **liste de vérifications manuelles** sur ton Mac |
| 23 | **Ventilateurs EN DERNIER** [mac] : trait mocké, helper SMAppService + XPC, chien de garde | ventilateurs.feature (mock) ; tests manuels documentés ; tout reste 🧪 tant que ce n'est pas vérifié |
| L1–L5 | Linux : FileMeta (atime + xbel), Trash, Watcher, CloudSync, Sensors / hwmon, puis helper systemd + polkit | les mêmes .feature, en CI Ubuntu |
| W1–W4 | Windows : FileMeta (NTFS + Zone.Identifier), Trash, Watcher, CloudSync, batterie ; noms courts `PROGRA~1` et attributs caché/système dans `forbidden` ; jonctions et fichiers OneDrive à la demande ; ventilateurs en lecture seule | les mêmes .feature, en CI Windows |

Pour les incréments 22, 23, L5 et W4, l'agent n'écrit **jamais** dans le matériel (`sudo`
est interdit dans `.claude/settings.json`). Les essais réels, c'est toi qui les fais.

---

## 6. Dépendances

Versions, dates de publication et licences vérifiées le 2026-10-08 : voir le tableau
complet dans `docs/RECHERCHE-PHASE0.md` (crates.io et npm). Points d'attention :

- `ort` est en **2.0.0-rc** : on fige la version exacte.
- `kamadak-exif` : dernière version en 2024, maintenance lente mais crate très utilisée
  (14,7 M téléchargements). Alternative à garder sous la main si un format RAW pose problème ❓.
- `smc` et `macsmc` sont **abandonnées** ⇒ accès SMC maison via `io-kit-sys`, en suivant
  le protocole documenté par smcFanControl et MacFanControl (MIT).
- `battery` est abandonnée depuis 2020 ⇒ `starship-battery` (son fork maintenu).
- TypeScript 7 est sorti en juillet 2026 : la compatibilité de typescript-eslint 8.71 est à
  vérifier à l'incrément 0 (résultat ci-dessous : TypeScript 6.0.3).
- Polices d'interface embarquées dans l'app (licence OFL), pas de chargement réseau.

Ajoutées à l'incrément 0, pour l'outillage seulement (vérifiées sur npm le 2026-10-08) :
`tauri-build` 2.7.1 (Apache-2.0 OR MIT, compagnon de `tauri`), `serde` 1 (MIT OR Apache-2.0,
sérialisation des réponses des commandes), `serde_json` 1.0.151 (tests de contrat),
`@sveltejs/vite-plugin-svelte` 7.3.1, `jsdom` 30.1.2 (environnement des tests Vitest), `svelte-check` 4.7.6, `@tsconfig/svelte`
5.0.8, `eslint-plugin-svelte` 3.23.0, `@eslint/js` 10.0.1, `globals` 17.13.0 — licences MIT sauf mention.
**TypeScript figé en 6.0.3** : typescript-eslint 8.71 exige `<6.1` et svelte-check `^5 || ^6`,
donc TypeScript 7 est exclu pour l'instant.

Ajoutées à l'incrément 1 : `walkdir` 2.5.0 (Unlicense/MIT, parcours du scan) et
`tempfile` 3.27.0 (MIT OR Apache-2.0, tests seulement), toutes deux listées dans
RECHERCHE-PHASE0.md.

Incrément 2 : `serde` 1 et `serde_json` 1.0.151 passent dans `organizer-core` (journal
JSONL), en plus des tests de contrat.

Incrément 3 : `zip` 8.6.0 (MIT, archives, compression deflate seule) dans le cœur ; nouveau
crate `organizer-os` avec `objc2` 0.6.5 + `objc2-foundation` 0.3.2 (MIT, corbeille macOS)
et `trash` 5.2.9 (MIT, corbeille freedesktop, **Linux seulement** : sous Windows la corbeille
est désactivée jusqu'au bloc W, le Shell pouvant supprimer définitivement sur clé USB ou
partage réseau).

Incrément 4 : `unicode-normalization` 0.1.25 (MIT OR Apache-2.0, chemins NFC/NFD sur macOS
et noms sans accents pour les catégories protégées) ; `proptest` 1.11.0 (MIT OR Apache-2.0,
tests seulement).

Livraison du 2026-10-09 (demandée par l'utilisateur : « utilise Claude, chacun met sa clé ») :
`ureq` 3.4.2 (MIT OR Apache-2.0, client HTTPS avec rustls, dans `organizer-os` seulement)
pour l'API Messages d'Anthropic. Le helper des ventilateurs (`crates/fan-helper`) n'a
**aucune** dépendance : IOKit est appelé directement (FFI), au lieu de `io-kit-sys`.

Toujours le 2026-10-09 (accord de l'utilisateur, « B : oui ») : `keyring` 3.6.3 (MIT OR
Apache-2.0), seulement sous macOS (`apple-native`) et Windows (`windows-native`), pour ranger
la clé Claude dans le trousseau du système.

Espace Photographe, P2 (accord du 2026-10-11, « oui » au plan §10.2) : `argon2` 0.6.0,
`chacha20poly1305` 0.11.0 (MIT OR Apache-2.0), `zeroize` 1.9.1, `getrandom` 0.3.4 (déjà
présent dans l'arbre de dépendances, aléa du système) dans le cœur ; `zeroize` aussi dans la
coquille Tauri. P3 : `blake3` 1.8.7 (CC0-1.0 OR Apache-2.0) dans le cœur. P4 :
`objc2-image-io`, `objc2-core-graphics`, `objc2-core-foundation` 0.3.2 (Zlib OR Apache-2.0
OR MIT, liaisons des frameworks Apple), dans `crates/media` seulement, sous macOS. P7 :
`objc2-vision` 0.3.2, `objc2` 0.6.5 et `objc2-foundation` 0.3.2 (même famille) dans
`crates/media` ; `zune-jpeg` 0.5.15 (MIT OR Apache-2.0 OR Zlib) dans le cœur. P12 :
`objc2-av-foundation` et `objc2-core-media` 0.3.2 dans `crates/media`.

2026-10-26 (accord du 2026-10-26 : « ajoute tous », après la liste des besoins non couverts) :
nouveau crate `organizer-native` (seul autre crate autorisé à appeler le système en FFI, comme
le helper des ventilateurs) avec `objc2` 0.6.5 et `objc2-foundation` 0.3.2, déjà présents ;
état iCloud d'un élément (`NSURLIsUbiquitousItemKey`).

Aucune dépendance n'est ajoutée sans ligne dans ce tableau et sans ton accord.

---

## 7. Modèle de menaces

→ `docs/THREATS.md`.

---

## 8. Direction de design (skill anti-slop-design)

Tu m'as délégué la décision : je n'ai donc pas posé les trois questions du skill.
Inférences, à corriger si besoin :

- **Audience** : une personne qui a des milliers de fichiers en vrac, inquiète de perdre
  quelque chose. Elle n'est pas forcément technique, mais se méfie d'une IA qui touche à
  ses fichiers.
- **Usage** : relire un plan de rangement et l'appliquer en confiance (« Appliquer » ou
  « Annuler »).
- **Ton** : **utilitaire**, au sens d'un instrument de précision, pas d'un tableau de bord
  marketing.

**Genre : modern-minimal. Base de thème : Cobalt** (cool, hairlines, un seul accent
cobalt, Space Grotesk + Inter + JetBrains Mono, rayons de 6 px). Adaptations nécessaires,
donc variante **custom « tuned »** à valider avec toi :
- Cobalt est un thème clair. `CLAUDE.md` impose le thème système clair **et** sombre ⇒ on
  dérive une variante sombre « graphite » à partir de la bande sombre de Cobalt
  (`oklch(~20% 0.016 260)`), en gardant le même accent.
- Pas de « héros », pas de page vitrine : c'est une application (portée composant du skill).
  Disciplines conservées : tokens verrouillés, pas de faux chrome de fenêtre, pas de titres
  en italique, plancher responsive (la fenêtre peut être réduite), aucun chiffre inventé.

**Parti pris visuel :** l'aperçu se lit comme un **diff du système de fichiers**.
- Une colonne « avant », une colonne « après », les déplacements alignés, en mono pour les chemins.
- Chaque ligne porte une pastille d'étage (règle · ressemblance · IA) et un niveau de confiance.
- Le journal se présente comme un registre horodaté.
- L'accent cobalt est réservé aux décisions : Appliquer, focus. Rien d'autre n'est coloré,
  sauf les refus des politiques, en couleur d'alerte.

---

## 9. Risques et questions ouvertes

**Questions à trancher par toi :**

- **Q1 — iCloud « Bureau et Documents ».** Si cette option est active, `~/Desktop` et
  `~/Documents` sont synchronisés. La politique « dossier cloud en synchro → aucune action »
  bloquerait alors les dossiers suivis par défaut. Options :
  (a) bloquer seulement les fichiers **en cours** de transfert ou non téléchargés
  (`NSURLUbiquitousItem*` ❓), et autoriser les fichiers synchronisés et stables ;
  (b) bloquer tout le dossier.
  Recommandation : (a), avec un déplacement dans le même conteneur iCloud uniquement.
- **Q2 — Modèle d'embeddings sans réseau.** fastembed télécharge le modèle au premier
  lancement, ce qui contredit le scénario « L'index reste local ». Recommandation : embarquer
  `multilingual-e5-small` (ONNX) dans les ressources de l'app (taille à mesurer ❓) plutôt
  que de le télécharger.
- **Q3 — Dossier protégé.** Chiffrement fichier par fichier avec `age` (portable,
  testable) contre une image disque chiffrée macOS (sparsebundle, propre à macOS).
  Recommandation : `age`. Inconvénient : il faut passer par l'app pour ouvrir un document.
- **Q4 — Périmètre du TP3.** Le kit est très gros, et le sujet impose OpenCode alors que ce
  dépôt n'a que `.claude/`. Tu as choisi le kit complet et Claude Code seul : je l'applique,
  mais je le rappelle avant le rendu.

- **Q5 — Dépôt git dans le dossier personnel.** Un scan est refusé si la racine ou l'un de
  ses parents est un dépôt git. Si tu gères tes fichiers de configuration avec un `.git`
  dans `~`, **tous** les scans sous `~` seront refusés. C'est le choix sûr, appliqué pour
  l'instant ; à revoir si c'est ton cas.

**Écarts assumés par rapport à SPEC §3.11 (incrément 1)** — plus stricts que la spec :
fichiers et dossiers cachés interdits sur les trois OS (pas seulement Linux) ; sur macOS,
`/usr`, `/bin`, `/sbin`, `/opt`, `/etc`, `/var`, `/private`, `/cores`, `/dev` interdits (sauf
le dossier temporaire de l'utilisateur `/private/var/folders/…/T`) ; paquets macOS
(`.rtfd`, `.sparsebundle`, `.pages` en dossier…) et médias de Musique (`~/Music/Music`,
`~/Music/iTunes`) protégés ; racine du disque refusée ; corbeille Windows (`$Recycle.Bin`)
et `System Volume Information` interdits ; `%SystemRoot%` fourni par l'adaptateur.

**Risques techniques :**

- **R1** — API privées macOS (IOHID, SMC) : peuvent casser à chaque version de macOS.
  Isolées derrière des traits, marquées 🧪.
- **R2** — Écriture SMC sur M3/M4/M5 : comportement documenté par des projets
  communautaires seulement, et M5 non testé. Risque de faire chauffer la machine si les
  garde-fous échouent ⇒ chien de garde, retour automatique au démarrage, essais manuels.
- **R3** — `setCodeSigningRequirement` avec SMAppService : des bugs sont signalés sur les
  forums Apple ⇒ prototype jetable avant l'incrément 23.
- **R4** — Pas d'E2E Tauri sur macOS : les parcours complets ne sont testés de bout en bout
  qu'en CI Linux et Windows.
- **R5** — Déplacements entre volumes et coupures : couverts par le journal écrit avant
  l'action et le test « crash au milieu », mais un disque plein pendant une copie reste à
  tester explicitement.
- **R7** — Exécuteur (incrément 2) : déplacement par lien dur puis retrait de l'ancien
  nom ; les déplacements entre volumes et vers exFAT/FAT (clés USB) sont **refusés** tant
  que la copie vérifiée n'existe pas. Sous Windows, sans identifiant de fichier dans `std`
  stable, l'identité se réduit à taille + date : un fichier modifié après le rangement n'y
  est plus annulable, et la reprise après crash n'y retire jamais un nom (doublons signalés).
- **R8** — Corbeille (incrément 3) : la vraie corbeille macOS n'est testée qu'en CI (le
  test toucherait la corbeille de la session) ; sous Linux, seuls les éléments situés sur
  le même volume que la corbeille personnelle sont acceptés ; un élément mis à la
  corbeille juste avant un crash est signalé mais ne peut être restauré qu'à la main.
- **R6** — Calibration : le jeu de démo est synthétique. La précision mesurée dessus n'est
  pas la précision réelle, d'où le bilan mensuel (§3.23), qui mesure la vraie précision sur
  ton PC.

**Décisions (2026-10-08) :** Q1 → (a) ; Q2 → modèle embarqué ; Q3 → `age` ; Q4 → rappel
avant le rendu.

---

## 10. Espace Photographe (phase 0 : plan seulement, aucun code)

> **2026-10-14 : l'Espace Photographe a été entièrement retiré de l'app, à ta demande.** Le
> tri (P4 à P14) l'avait été le même jour, puis le reste (règles, mot de passe et coffre,
> import, sauvegardes). Plus aucun code `photo` dans le dépôt ; `argon2`, `chacha20poly1305`,
> `getrandom`, `zeroize` et `blake3` ne sont plus des dépendances. Ce chapitre reste comme
> historique du plan et des mesures.

Demandé le 2026-10-11. Spécification : `docs/SPEC-photo.md` (règles d'utilisation reprises
mot pour mot). Scénarios : `features/photo.feature`. Toutes les règles existantes
s'appliquent sans exception : aperçu avant action, journal écrit avant chaque action,
annulation, corbeille uniquement, politiques non contournables, zones interdites, aucune
photo envoyée à une IA cloud. **Rien n'est codé avant ta validation de ce plan.**

### 10.1 Architecture

**Où vit le code.**

| Partie | Crate | Ce qu'elle fait |
|---|---|---|
| `photo::lock` | `organizer-core` | règles acceptées, mot de passe, clé, verrouillage, délai après échecs (pur, testable) |
| `photo::vault` | `organizer-core` | coffre chiffré : miniatures, aperçus, scores, index des séances, réglages |
| `photo::analysis` | `organizer-core` | netteté, rafales, exposition, séances, paires RAW+JPEG (sur des pixels déjà décodés) |
| `photo::xmp` | `organizer-core` | lecture et écriture des fichiers XMP à côté des RAW |
| `photo::import` | `organizer-core` | plan d'import (quoi copier, où, quoi ignorer) ; la copie passe par l'exécuteur |
| `media` (trait `MediaReader`) | `organizer-os` | aperçu intégré des RAW, EXIF, métadonnées vidéo, visages et yeux ; macOS : ImageIO, Vision, AVFoundation |
| commandes `photo_*` | `src-tauri` | coquille fine ; la clé ne quitte jamais le processus Rust |
| page « Espace Photographe » | `ui/` | règles, mot de passe, tri au clavier, loupe, comparaison |

L'exécuteur (`exec.rs`) reste **le seul** à toucher au disque. Il gagne trois genres
d'action, chacun journalisé avant d'agir et annulable :

1. **copier** (import, export) : création exclusive à la destination, jamais d'écrasement ;
2. **déplacer vers `Rejetées/`** : déplacement existant ;
3. **écrire un XMP** : voir la question P-Q5 sur le remplacement d'un XMP existant.

**Le mot de passe et la clé.**

- Au premier accès, l'app tire une **clé de données** aléatoire de 32 octets.
- Le mot de passe passe par **argon2id**, avec un sel aléatoire de 16 octets. Les paramètres
  sont choisis pour durer environ 0,5 s sur la machine : ce sera **mesuré**, pas estimé ❓.
  Il en sort une **clé de mot de passe**, qui chiffre la clé de données
  (XChaCha20-Poly1305).
- Sur le disque (`photo/verrou.json`), il n'y a que le sel, les paramètres argon2id et la
  clé de données chiffrée. **Ni le mot de passe, ni aucune clé en clair.**
- Pour vérifier le mot de passe, l'app essaie de déchiffrer la clé de données. Une
  empreinte séparée du mot de passe est inutile.
- Changer de mot de passe ne rechiffre que la clé de données, pas tout le cache.
- En mémoire, la clé de données reste dans le processus Rust, effacée à la fermeture
  (`zeroize`). Elle n'est **jamais** envoyée à l'interface web.
- Le verrouillage efface la clé de mémoire. Il a lieu :
  - après 10 minutes d'inactivité (réglable) ;
  - à la mise en veille (notification `NSWorkspaceWillSleepNotification`) ;
  - à la fermeture de l'app.
- Délai progressif après des échecs (1 s, 2 s, 4 s… plafonné). Le compteur est en clair,
  car il doit être lisible avant le déverrouillage. Il freine la personne devant l'écran,
  **pas** quelqu'un qui copie le fichier pour essayer des mots de passe ailleurs : contre
  ça, c'est argon2id et les 12 caractères minimum qui protègent (THREATS P3).
- **Touch ID** : voir P-Q1. Sans signature Apple, Touch ID ne peut être qu'un geste de
  confort, pas une vraie protection.

**Ce qui est chiffré et ce qui ne l'est pas.**

| Chiffré (clé de données) | En clair, et pourquoi |
|---|---|
| Miniatures et aperçus en cache, un fichier par photo, nommé par HMAC du chemin : les noms de fichiers ne fuient pas | **Photos et vidéos originales** : ce sont tes fichiers ; les chiffrer les rendrait illisibles par le Finder et Lightroom (règle 5) |
| Scores (netteté, yeux, exposition), piles de rafales | **Fichiers XMP** : Lightroom, Capture One et Bridge doivent pouvoir les lire (§2.5) |
| Index des séances, noms donnés aux séances, réglages de l'espace, empreintes d'import | **Acceptation des règles** (version et date) : lue avant le mot de passe |
| | **Sel, paramètres, clé chiffrée, compteur d'échecs** : nécessaires pour déverrouiller |
| | **Journal de l'exécuteur** (chemins des photos importées, rejetées, déplacées) : il doit rester lisible pour la reprise après un plantage, même verrouillé (P-Q6) |

Les miniatures sont envoyées à l'interface par un protocole interne de Tauri, déchiffrées en
mémoire, avec `Cache-Control: no-store`. Il reste à vérifier que la WebView n'en garde
aucune copie sur le disque ❓ (incrément P2, test « cache en clair »).

### 10.2 Bibliothèques (vérifiées sur crates.io le 2026-10-11)

Principe : sur macOS, la cible principale, on utilise **les outils du système** (ImageIO,
Vision, AVFoundation). Ils ne posent aucun problème de licence, ne demandent aucun modèle
à télécharger, et sont déjà optimisés. Les crates Rust servent pour ce qui est portable.
**Aucune n'est ajoutée sans ton accord** (PLAN §6).

**Lire les RAW et leur aperçu JPEG intégré**

| Option | Version, date | Licence | Maintenance | Avis |
|---|---|---|---|---|
| **ImageIO** (système macOS) via `objc2-image-io` | 0.3.2, 2025-10-04 | Zlib OR Apache-2.0 OR MIT | même famille que `objc2` déjà utilisé | **recommandé sur macOS**. Il lit l'aperçu intégré sans développer le RAW (`CGImageSourceCreateThumbnailAtIndex`), plus l'EXIF et le TIFF. Les boîtiers pris en charge sont listés par Apple, et la liste macOS 27 (6 octobre 2026) contient les Sony Alpha 7 à 7 V, 6000 à 6700, et les Canon EOS R, Nikon Z et Fujifilm X récents ([support.apple.com/127493](https://support.apple.com/en-us/127493)). DNG : prise en charge de base pour tous les boîtiers. Ton boîtier exact est à vérifier dans la liste ❓ |
| `rawler` (dnglab) | 0.8.0, 2026-08-30 | **LGPL-2.1** | active ; liste de boîtiers fournie (Sony ILCE-7M3, 7M4, 6700… CR3, NEF, RAF, ARW « ✅ ») | très complet, mais **LGPL** : lié statiquement dans une app MIT, il faudrait permettre de le remplacer et le relier (code source et objets). À éviter sauf décision contraire (P-Q2) |
| `rawloader` | 0.37.2, 2026-08-15 | **LGPL-2.1** | active | même problème de licence, et ne lit pas le CR3 ❓ |
| `imagepipe` | 0.5.1, 2026-08-15 | **LGPL-3.0-only** | active | **exclu** (LGPL-3) |
| `rsraw` (LibRaw) | 0.1.1, 2026-03-21 | MIT pour la liaison, mais LibRaw est en **LGPL-2.1 ou CDDL-1.0** | très peu utilisée (5 585 téléchargements) | **exclu** : C++ à compiler, peu suivi |
| `libraw-rs` | 0.0.4, 2021-02-02 | MIT/Apache-2.0 + LibRaw | **abandonnée** | **exclu** |
| Extraction maison (sans dépendance) | — | MIT (le nôtre) | — | **plan B, hors macOS** : ARW, NEF et DNG sont des TIFF (aperçu repéré par les balises de l'EXIF) ; RAF a l'adresse du JPEG dans son en-tête ; CR3 est en ISO-BMFF (boîte d'aperçu). À écrire seulement si Linux ou Windows le demandent |

**EXIF, XMP et métadonnées vidéo**

| Crate | Version, date | Licence | Usage |
|---|---|---|---|
| `nom-exif` | 3.8.0, 2026-09-07 | MIT (champ crates.io « non-standard », fichier LICENSE vérifié : MIT) | EXIF des images (JPEG, HEIC, TIFF, **RAF, CR3**) **et** métadonnées vidéo (MP4, MOV, MKV) ; ARW et NEF, qui sont des TIFF, à vérifier ❓ |
| `kamadak-exif` | 0.6.1, 2024-11-06 | BSD-2-Clause | déjà prévue au PLAN §6 ; maintenance lente ; solution de secours |
| `quick-xml` | 0.42.0, 2026-08-22 | MIT | lire et écrire les XMP à côté des RAW (petit modèle maison, pas de C++) |
| `xmp_toolkit` (Adobe) | 1.12.1, 2026-03-19 | MIT OR Apache-2.0 | **non retenu** : compile le XMP Toolkit C++ d'Adobe, trop lourd pour quelques champs |
| AVFoundation via `objc2-av-foundation` | 0.3.2, 2025-10-04 | Zlib OR Apache-2.0 OR MIT | vidéos sur macOS : durée, codec, images par seconde, images pour l'aperçu en survol |
| `mp4` | 0.14.0, 2023-08-01 | MIT | **non retenu** : plus publiée depuis 2023 |
| `little_exif` | 0.6.23, 2026-01-13 | MIT OR Apache-2.0 | export : retirer le GPS **des copies JPEG** (P-Q8) |

**Détecter visages et yeux, en local**

| Option | Version, date | Licence | Avis |
|---|---|---|---|
| **Vision** (système macOS) via `objc2-vision` | 0.3.2, 2025-10-04 | Zlib OR Apache-2.0 OR MIT | **recommandé** : `VNDetectFaceRectanglesRequest` (visages), `VNDetectFaceLandmarksRequest` (contours des yeux), `VNDetectFaceCaptureQualityRequest` (qualité du visage, utile pour « meilleure de la rafale »). Vision n'a pas de détecteur « yeux fermés » : on le calcule à partir des contours (rapport hauteur/largeur de l'œil). Les noms exacts exposés par la crate sont à vérifier à l'incrément ❓ |
| `rustface` | 0.1.7, 2021-06-25 | BSD-2-Clause | **exclu** : abandonnée depuis 2021, visages seulement |
| `ort` + un modèle ONNX | 2.0.0-rc.13, 2026-07-28 | MIT OR Apache-2.0 (licence du modèle à vérifier) | hors macOS, plus tard ; encore en version candidate |
| `tract-onnx` | 0.23.8, 2026-09-21 | MIT OR Apache-2.0 | alternative 100 % Rust à `ort`, plus tard |

**Images, calculs et sécurité**

| Crate | Version, date | Licence | Usage |
|---|---|---|---|
| `zune-jpeg` | 0.5.15, 2026-03-26 | MIT OR Apache-2.0 OR Zlib | décoder les aperçus JPEG (rapide) |
| `fast_image_resize` | 6.1.0, 2026-07-21 | MIT OR Apache-2.0 | réduire les aperçus à une taille fixe avant l'analyse |
| `image_hasher` | 3.1.1, 2026-02-21 | MIT OR Apache-2.0 | empreinte visuelle pour les rafales (`img_hash`, son ancêtre, est arrêtée depuis 2021) |
| `image` / `imageproc` | 0.25.10 / 0.27.0 | MIT OR Apache-2.0 / MIT | **non retenues au départ** : le laplacien et l'histogramme tiennent en quelques dizaines de lignes testées |
| `argon2` | 0.6.0, 2026-08-27 | MIT OR Apache-2.0 | dériver la clé du mot de passe (RustCrypto) |
| `chacha20poly1305` | 0.11.0, 2026-06-28 | Apache-2.0 OR MIT | chiffrer le coffre (XChaCha20 : nonces aléatoires sans risque de collision) |
| `zeroize` | 1.9.1, 2026-10-06 | Apache-2.0 OR MIT | effacer la clé de la mémoire |
| `blake3` | 1.8.7, 2026-08-20 | CC0-1.0 OR Apache-2.0 | empreintes d'import et de sauvegarde (déjà listée en phase 0) |
| `objc2-local-authentication` | 0.3.2, 2025-10-04 | Zlib OR Apache-2.0 OR MIT | Touch ID (P-Q1) |
| `objc2-disk-arbitration` | 0.3.2, 2025-10-04 | Zlib OR Apache-2.0 OR MIT | savoir quand une carte est branchée ou éjectée (ou simplement surveiller `/Volumes` avec `notify`, déjà utilisé) |

### 10.3 Détection du flou : méthode et limites

**Méthode.**

1. Partir de l'aperçu intégré au RAW (ou du JPEG), réduit à une taille fixe (côté long de
   1024 px) pour que les scores se comparent d'un boîtier à l'autre.
2. Choisir **la zone du sujet** :
   - les yeux, si Vision les trouve ;
   - sinon le visage ;
   - sinon la case la plus détaillée d'une grille de 8 × 8, celle où les contours sont
     les plus forts.
3. Calculer le score : **variance du laplacien** sur la luminance de cette zone (mesure
   classique de mise au point), avec un second avis, l'énergie de gradient de Sobel
   (« Tenengrad »).
4. Badge « Possiblement floue » sous un seuil réglable. La raison est toujours affichée :
   score, seuil, zone (« score de netteté 12, seuil 30, zone : visage »).

**Limites, connues à l'avance.**

- **Flou volontaire**, comme un filé ou une pose longue : la zone du sujet aide, mais une
  photo floue exprès sera signalée. C'est une suggestion, c'est toi qui décides (règle 7).
- **Faible profondeur de champ** : si la mise au point est sur un sujet sans visage (un
  objet, un animal), la case « la plus détaillée » peut être la bonne… ou l'arrière-plan.
- **Bruit à ISO élevé** : le bruit ressemble à du détail et fait monter le score. Il faut
  un léger lissage avant le calcul, et un seuil qui dépend de l'ISO lu dans l'EXIF.
- **Scènes sans contraste** (brouillard, nuit, ciel) : score bas même si c'est net.
- **Aperçu intégré** : déjà accentué et compressé par le boîtier. Si l'aperçu est trop
  petit, la photo est marquée « analyse impossible », pas « floue ».

**Validation.** Le jeu de test du §10.5 donne la précision et le rappel **mesurés** à chaque
seuil, enregistrés dans `eval/results/`. Aucun chiffre n'est annoncé avant d'avoir été
mesuré. Ensuite, un essai sur tes propres photos, que tu étiquettes toi-même « nette » ou
« floue » : seuls les résultats sont gardés, les photos ne quittent pas ton disque et ne
sont pas versionnées.

**Les autres suggestions, avec la même prudence.**

- **Rafales** : photos à moins de N secondes d'écart (date et fraction de seconde lues dans
  l'EXIF) **et** visuellement proches (empreinte visuelle). La meilleure est la plus nette,
  avec les yeux ouverts et la meilleure qualité de visage si c'est un portrait.
- **Yeux fermés** : seulement sur les visages assez grands. Limites : lunettes de soleil,
  profils, sourires qui plissent les yeux.
- **Exposition** : part des pixels à 250 ou plus (cramés) ou à 5 ou moins (bouchés) dans
  l'aperçu. Limite : l'aperçu JPEG applique la courbe du boîtier, alors que le RAW a
  souvent plus de marge dans les hautes lumières. D'où le badge « possiblement cramée »,
  jamais une certitude.

### 10.4 Incréments (dans l'ordre demandé)

Chaque incrément a ses tests, suit les règles du dépôt (`npm run check` vert, revue) et
passe par `/increment`.

**Décisions du 2026-10-11** (« oui » au plan) : mot de passe seul, sans Touch ID (P-Q1 a) ;
ImageIO sur macOS, LGPL écartée (P-Q2) ; cartes seulement (P-Q4) ; exception XMP journalisée
(P-Q5) ; journal en clair (P-Q6) ; rejet = `xmp:Rating -1` + `Rejetées/` (P-Q7) ; GPS retiré
des copies JPEG seulement (P-Q8) ; dépendances du §10.2 acceptées. Boîtier et version de
Lightroom : encore à préciser.

**État :** P1 fait le 2026-10-11 (`crates/core/src/photo/rules.rs`, `ui/src/tabs/PhotoRules.svelte`,
`PhotoSpace.svelte` ; tests `crates/core/tests/photo.rs` et `ui/src/tabs/photo.spec.ts`, dont la
comparaison mot pour mot avec SPEC-photo §2.0).
P2 fait le 2026-10-11 (`photo/lock.rs`, `photo/vault.rs`, `src-tauri/src/photo.rs`) :
argon2id **256 Mio, 5 passes, 1 fil, mesuré à 0,47 s** par essai sur le MacBook Pro M4 en
build release (le réglage 64 Mio / 3 passes ne prenait que 0,06 s) ; XChaCha20-Poly1305 ;
délai 1, 2, 4… s après 3 échecs (plafond 300 s) ; verrouillage après 5 à 60 min d'inactivité
(10 par défaut), à la mise en veille (saut de l'horloge murale) et à la fermeture ;
réinitialisation par destruction de la clé chiffrée puis vidage du coffre.
P3 fait le 2026-10-11 (`photo/import.rs`, `exec::copy_verified`) : cartes reconnues à leur
`DCIM` (et vidéos Sony de `PRIVATE/M4ROOT/CLIP`), copie dans un fichier caché temporaire,
relue et comparée par BLAKE3, puis lien vers le nom définitif (jamais d'écrasement ; copie
directe relue sur exFAT, sans liens durs) ; déjà importés reconnus par l'index chiffré **et**
par le fichier identique déjà à sa place ; un dossier par jour local `AAAA/AAAA-MM-JJ Séance/RAW|JPEG|Vidéos`.
Testé sur une fausse carte de 200 ARW + 10 vidéos : 210 copiés et vérifiés, carte identique
(empreintes et dates). Reste à mesurer la vitesse sur une vraie carte ❓.
P4 fait le 2026-10-11 : nouveau crate `crates/media` (`organizer-media`), seul autre endroit
avec du code `unsafe` (appels ImageIO, confinés dans `imageio.rs`, chaque bloc justifié,
mêmes règles que le helper des ventilateurs). Aperçu intégré lu par ImageIO, mis en cache
**chiffré** dans le coffre sous un nom BLAKE3 avec clé (le nom ne révèle ni le chemin ni la
photo), affiché en `data:` sans fichier en clair. **Mesuré** sur un vrai RAW (DNG) de la
machine de dev : aperçu 1024 px + EXIF en 0,26 s (premier appel, build release).
P5 et P6 faits le 2026-10-11 (`photo/cull.rs`) : touches P, X, U, 0 à 5, 6 à 9 (comme
Lightroom), avance automatique réglable, filtres (gardées, rejetées, non triées, étoiles,
couleur), loupe Z à 100 %, comparaison C de 2 à 4 photos (Maj + clic) avec défilement
synchronisé. Marques chiffrées dans le coffre, par séance ; aucun fichier ne bouge. Une paire
RAW + JPEG (même dossier, ou `RAW/` et `JPEG/` de la même séance) est une seule photo, ses
fichiers toujours marqués ensemble. La loupe se centre ; le centrage sur la zone nette ou les
yeux viendra avec P7 et P10.
P7 fait le 2026-10-11 (`photo/quality.rs`, `crates/media/src/vision.rs`) : aperçu 1024 px,
visages et contour des yeux par **Vision, sur la machine**, netteté mesurée sur les yeux, le
visage ou la case la plus nette d'une grille 8 × 8. Mesure **directionnelle** (variance de la
dérivée seconde horizontale et verticale, on garde la plus faible) : un laplacien global
laissait passer le flou de bougé (score 330 pour un bougé de 9 px). **Jeu de test généré
(24 cas, 3 graines)** : 24 sur 24 corrects au seuil 15 ; nettes de 18,6 à 155,7, floues ou
bougées de 0,8 à 8,5 (la marge la plus faible : fond flou sans visage, 18,6). **Mesuré sur une
vraie photo** (DNG de la machine de dev, build release) : visage trouvé, zone « yeux »,
score 74 ; 0,23 s pour la première photo (chargement de Vision), puis 0,04 s par photo,
soit environ 26 photos par seconde. Reste à valider sur tes vraies séances ❓.
P8, P9 et P10 faits le 2026-10-11 (`photo/quality.rs`) :
- **rafales** : photos consécutives à 1,5 s d'écart au plus (heure EXIF avec la fraction de
  seconde) **et** visuellement proches (empreinte dHash 64 bits, 14 bits d'écart au plus) ; la
  meilleure = yeux ouverts d'abord, puis la plus nette. Testé : 8 photos en 2,45 s, légèrement
  décalées, forment une pile, la plus nette est suggérée ; une photo 10 s plus tard ou d'une
  autre scène n'y entre pas ;
- **exposition** : part des pixels à 250 ou plus (seuil 2 %) et à 5 ou moins (seuil 5 %) sur
  l'aperçu, histogramme en 64 classes affiché. Limite connue : l'aperçu JPEG applique la courbe
  du boîtier, le RAW a souvent plus de marge, d'où « possiblement » ;
- **yeux fermés** : ouverture = hauteur / largeur du contour de l'œil donné par Vision, sous
  0,16 pour les **deux** yeux (un clin d'œil ne compte pas), seulement si l'œil fait au moins
  6 px de large. Testé sur des contours synthétiques ; **à valider sur de vrais portraits** ❓.

P11 fait le 2026-10-11 (`photo/xmp.rs`, `exec::write_sidecars`, `exec::undo_sidecars`) :
`DSC0001.ARW` → `DSC0001.xmp` ; étoiles en `xmp:Rating`, **rejet = -1**, étiquette en
`xmp:Label` (« Red »… ; « Rouge »… compris à la lecture). Un XMP existant est **mis à jour**
(seuls ces deux champs, les `crs:*` de Lightroom gardés) ; P-Q5 appliquée : seule exception à
« jamais d'écrasement », limitée aux `.xmp`, ancien et nouveau contenu notés au journal
`photo/xmp-journal.jsonl` **avant** d'écrire, fichier changé depuis l'aperçu laissé tel quel,
annulation = anciens contenus rétablis et XMP créés **à la corbeille**. Écriture par un bouton
avec aperçu (jamais à chaque touche). Un tri fait ailleurs est repris de l'XMP. Le « garder »
n'a pas d'équivalent portable : il reste dans le coffre. Compatibilité Lightroom / Capture
One / Bridge à vérifier sur ta machine ❓.

P12 fait le 2026-10-11 (`crates/media/src/avfoundation.rs`) : durée, résolution, cadence et
format lus par AVFoundation ; image de la vidéo pour la grille et quatre images pour
l'aperçu au survol, en cache chiffré ; « clip court ? » sous 2 s ; vidéos identiques (même
taille, puis même empreinte BLAKE3 : une vidéo n'est lue entière que si une autre a
exactement sa taille) ; tri par date, résolution ou cadence ; mêmes touches de tri que les
photos. **Mesuré sur une vraie vidéo** de la machine de dev (MOV 1920 × 1080, 30 i/s, avc1,
26,7 s) : métadonnées et quatre images en 0,15 s. AVFoundation : API synchrones marquées
dépréciées par Apple mais disponibles (`allow(deprecated)` dans ce seul module).

P13 fait le 2026-10-11 (`photo/cull.rs`) : séances détectées (plus de 2 h sans photo,
`DEFAULT_SESSION_GAP_SECS`), rangées en dossiers `AAAA-MM-JJ Nom/` ; rejets suggérés (floue
sous le seuil, yeux fermés, clip de moins de 2 s ; l'exposition n'en fait pas partie, elle est
souvent voulue) acceptés **en un lot** après aperçu, sans jamais écraser un « garder », et
annulables (état d'avant gardé chiffré) ; rejetées rangées dans `Rejetées/` (avec leur JPEG
et leur XMP) ou mises à la corbeille, **par la commande `act` habituelle** : politiques
(une photo récente peut être refusée à la corbeille), journal avant chaque action,
annulation. Aucune nouvelle façon de toucher au disque.

P14 fait le 2026-10-11 (`photo/export.rs`, `photo/gps.rs`, `exec::write_new_verified`) :
copies des photos gardées (ou d'au moins N étoiles, rejetées exclues) avec tous leurs
fichiers, vers un dossier de livraison hors de la séance, jamais par-dessus un fichier, chaque
copie relue. P-Q8 appliquée : position GPS retirée des **copies JPEG** seulement (dossier GPS
EXIF vidé, valeurs mises à zéro, bloc XMP contenant `exif:GPS` retiré ; la structure ne bouge
pas) ; RAW, HEIC et vidéos copiés tels quels, et l'aperçu le dit. Testé sur un JPEG construit
avec une latitude connue : elle n'est plus dans la copie, l'image et l'original sont intacts.

P15 fait le 2026-10-11 (`photo/backup.rs`) : emplacements de sauvegarde déclarés (chiffrés
dans le coffre) ; chaque original de la séance est cherché, **identique** (même taille,
puis même BLAKE3 ; un fichier renommé compte, un autre contenu de même taille non), dans ces
emplacements, sans rien y écrire ; une copie restée dans le cloud n'est pas lue (« non
vérifiable ») ; 2 minutes au plus ; alerte « Cette séance n'existe qu'à un seul endroit ».
Onglet « Sauvegardes » de l'espace. Les journaux de l'espace (`imports.jsonl`,
`xmp-journal.jsonl`) sont listés et vidés par Confidentialité.

**Retrait du tri (2026-10-14, à ta demande).** Tout ce qui servait au tri des photos et des
vidéos a été retiré de l'app : P4 à P14 (lecture des aperçus, tri au clavier, paires,
netteté, rafales, exposition, yeux fermés, XMP, vidéos, séances et rejetées, export). Le
crate `crates/media` (ImageIO, Vision, AVFoundation) et `zune-jpeg` ne sont plus des
dépendances. Restent : P1 (règles), P2 (mot de passe, coffre, verrouillage), P3 (import
vérifié) et P15 (sauvegardes). Les paragraphes P4 à P14 ci-dessus restent comme historique.

Avant le retrait : **les 15 incréments du plan étaient faits.** Restent à vérifier sur ta machine, avec tes
vraies photos : la vitesse d'import sur une vraie carte, la justesse du flou et des yeux
fermés sur tes séances, et la compatibilité des XMP avec ton logiciel ❓.

| # | Incrément | Fini quand | Scénarios couverts |
|---|---|---|---|
| P1 | **Règles d'utilisation** : texte v1 mot pour mot, défilement jusqu'en bas + case à cocher, Refuser, version et date enregistrées, FR et EN, clavier et VoiceOver | tests d'interface : bouton désactivé tant que le texte n'est pas lu, rien créé si refus, nouvelle version redemandée | 1 à 6 |
| P2 | **Verrouillage** : création (12 caractères minimum), argon2id, clé de données, coffre chiffré, verrouillage auto (inactivité, veille, fermeture), délai après échecs, réinitialisation | test « cache sur disque illisible en clair » ; paramètres argon2id mesurés ; réinitialiser ne touche aucune photo | 7 à 10 |
| P3 | **Import vérifié** depuis une carte : détection de `/Volumes/*/DCIM`, plan d'import (aperçu), copie par l'exécuteur, empreinte BLAKE3 relue sur la destination, fichiers déjà importés ignorés, rapport | fausse carte de 200 ARW + 10 vidéos en dossier temporaire, empreintes de la carte identiques avant et après | 11, 12 |
| P4 | **Lecture rapide des RAW** : aperçu intégré par ImageIO, miniatures chiffrées, EXIF (appareil, objectif, focale, ouverture, vitesse, ISO) | vitesse en photos par seconde **mesurée** sur le jeu de test | — |
| P5 | **Tri au clavier** : P, X, U, 1 à 5, 6 à 9, Z, C, flèches, loupe 100 %, comparaison 2 à 4 photos, filtres | tests d'interface clavier | — |
| P6 | **Paires RAW + JPEG** liées | rejeter l'ARW rejette le JPG | 17 |
| P7 | **Score de netteté** (§10.3) | précision et rappel mesurés sur le jeu de test ; arrière-plan flou volontaire non signalé | 13, 14, 15 |
| P8 | **Rafales** | 8 photos en moins de 3 s → une pile, la plus nette en tête | 16 |
| P9 | **Exposition** : histogramme, zones cramées ou bouchées | images de test à exposition connue | — |
| P10 | **Yeux fermés** (Vision) | visages de test, yeux ouverts et fermés | — |
| P11 | **Écriture XMP** (notes, choix, étiquettes), lecture des XMP existants | l'empreinte de l'ARW est inchangée ; vérifié par `exiftool` et dans ton Lightroom | 18 |
| P12 | **Vidéos** : métadonnées, aperçu en survol, clips très courts, doublons | — | — |
| P13 | **Séances et dossiers** : regroupement par écart de temps, nommage, `Rejetées/`, « accepter les suggestions » en un lot annulable | 12 rejets acceptés puis annulés : tout revient | 19 |
| P14 | **Export de la sélection** (copies, option sans GPS) | aucun original modifié ; GPS absent des copies JPEG | — |
| P15 | **Vérification des sauvegardes** | séance présente à un seul endroit signalée | 21 |

Le scénario 20, « Aucune photo vers le cloud », est vérifié à **chaque** incrément :
- un test d'architecture interdit à `photo::*` d'appeler `claude` ou le réseau ;
- un test réseau échoue si une requête part pendant une analyse.

### 10.5 Jeu de photos de test, avec les bonnes réponses

- **Formats RAW** : échantillons de raw.pixls.us, sous licence **CC0** (domaine public),
  vérifiée sur le site. Ils ne sont **pas** versionnés : un script les télécharge avec leurs
  empreintes. Il reste à vérifier que ARW, CR3, NEF, DNG et RAF y sont bien disponibles ❓.
  Pour les tests unitaires, de petits fichiers TIFF et DNG **générés**, avec un JPEG intégré
  connu.
- **Netteté** : des images nettes générées (motifs, textes, scènes synthétiques), puis
  dégradées de façon connue :
  - flou gaussien σ = 1, 2, 4 ;
  - flou de bougé avec un noyau donné ;
  - « faible profondeur de champ » simulée : sujet net, fond flouté.

  Chaque image a sa réponse attendue (« nette » ou « floue ») dans `eval/photo/attendu.json`,
  sur le modèle de `eval/` existant.
- **Rafales** : suites de 8 images légèrement décalées avec des dates EXIF à moins de 3 s,
  mêlées à des images différentes. Réponse : les piles attendues et la meilleure de chaque.
- **Exposition** : images à pourcentage connu de pixels saturés ou bouchés.
- **Visages et yeux** : photos de portraits libres de droits (domaine public ou CC0, source
  et licence notées une par une ❓), yeux ouverts et fermés.
- **Mesures** : précision, rappel et temps par photo, enregistrés à chaque exécution. Aucun
  chiffre dans la doc qui ne vienne de ces mesures.

### 10.6 Risques et questions ouvertes

**À trancher par toi :**

- **P-Q1 — Touch ID.** Lier vraiment la clé à Touch ID (trousseau « data protection » avec
  accès biométrique) exige une app **signée** avec un identifiant Apple. Sans ça, macOS
  répond l'erreur -34018 ([forum Apple](https://developer.apple.com/forums/thread/684453),
  [-34018](https://developer.apple.com/forums/thread/114456)). Organizer n'est pas signé.
  Options :
  - (a) mot de passe seulement pour l'instant ;
  - (b) Touch ID comme simple geste de confort (la clé reste dans le trousseau ordinaire,
    protection plus faible) ;
  - (c) signer l'app (compte développeur Apple payant).

  **Recommandation : (a)**, puis (c) si l'app est un jour signée.
- **P-Q2 — Licence LGPL.** Sur Linux et Windows, utiliser `rawler` (LGPL-2.1) avec ses
  obligations, ou écrire notre propre extracteur d'aperçu (MIT). **Recommandation :** macOS
  avec ImageIO d'abord, et la question reportée.
- **P-Q3 — Ton boîtier.** Quel modèle exact (Sony ?) : il faut vérifier qu'il est dans la
  liste ImageIO de macOS 27.
- **P-Q4 — Appareil branché en USB.** Un boîtier branché en USB (et non une carte) n'apparaît
  pas comme un disque ; il faut le framework ImageCaptureCore. **Recommandation :** cartes et
  lecteurs seulement en P3, le boîtier en USB plus tard.
- **P-Q5 — Remplacer un XMP existant.** La règle F1 interdit d'écraser un fichier. Mettre à
  jour un XMP oblige à le remplacer. **Proposition :** une exception limitée aux `.xmp`, dans
  `exec.rs` seulement : ancienne version gardée dans le journal, remplacement atomique,
  annulable, et seuls nos champs modifiés (les réglages Lightroom `crs:*` sont conservés).
- **P-Q6 — Chemins dans le journal.** Le journal de l'exécuteur garde en clair les chemins
  des photos importées, rejetées ou déplacées. Le chiffrer empêcherait la reprise après un
  plantage tant que l'espace est verrouillé. **Recommandation :** le garder en clair, et le
  dire dans l'écran du mot de passe (THREATS P5).
- **P-Q7 — « Rejeter » et Lightroom.** Selon des sources de forums, à confirmer avec tes
  versions :
  - **Bridge** note un rejet comme `xmp:Rating = -1` ;
  - **Lightroom Classic** a longtemps gardé ses drapeaux « choisi / rejeté » dans son
    catalogue seulement ; depuis la 13.2, il les écrit dans le XMP, avec un bogue signalé
    ([forum Adobe](https://community.adobe.com/t5/lightroom-classic-bugs/p-flag-not-saved-to-xmp-if-xmp-pick-missing-from-file-metadata/idi-p/14479660)) ;
  - **Capture One** lit surtout les étoiles
    ([forum Capture One](https://support.captureone.com/hc/en-us/community/posts/360012347678-Importing-Ratings-and-Colour-Tags)).

  Les étoiles sont donc la seule information vraiment portable. Le rejet sera écrit en
  `xmp:Rating = -1` **et** le fichier rangé dans `Rejetées/`. La compatibilité exacte est
  à tester avec chaque logiciel, et documentée. Tu as « Adobe Lightroom », la version
  cloud : quelle version utilises-tu ?
- **P-Q8 — GPS à l'export.** Retirer le GPS des copies JPEG est sûr. Le retirer d'une copie
  RAW demande d'écrire dans un RAW. **Recommandation :** RAW exportés tels quels, avec un
  avertissement.

**Risques techniques :**

- **PR1** — La lecture des RAW par macOS dépend de la version de macOS et du boîtier. Un
  boîtier récent peut ne pas être reconnu avant une mise à jour.
- **PR2** — Les aperçus intégrés varient en taille et en qualité selon les boîtiers. La
  fiabilité de la netteté sera mesurée par boîtier.
- **PR3** — WebView et cache disque des miniatures déchiffrées : à vérifier (§10.1).
- **PR4** — La copie vérifiée relit la destination, mais le cache du système peut renvoyer
  les octets encore en mémoire au lieu de les relire sur le disque. Il faut tester une
  lecture sans cache (`F_NOCACHE` sous macOS) ❓.
- **PR5** — La carte est retirée pendant l'import : le fichier partiel n'est jamais compté,
  il est copié sous un nom temporaire puis renommé vers un nom libre, et l'import reprend.
- **PR6** — La vitesse (photos par seconde, Mo/s d'import) est inconnue tant qu'elle n'est
  pas **mesurée**. Aucune promesse avant.
- **PR7** — Treize dépendances nouvelles, plus deux optionnelles (Touch ID, détection des cartes) : chacune demande ton accord, et
  `cargo audit` en CI les surveille.
