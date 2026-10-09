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
