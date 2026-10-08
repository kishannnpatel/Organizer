# Organizer

Rangement de fichiers assisté, qui **ne peut pas** faire de dégâts. Tu choisis un dossier, il
te montre l'aperçu « avant → après » avec la raison de chaque déplacement, tu décoches ce que
tu veux garder, tu appliques — et tout s'annule d'un clic. Application de bureau Tauri v2 :
cœur Rust, interface Svelte.

![Aperçu d'un dossier en désordre](captures/01-apercu-dossier-demo.jpg)

## Lancer

Prérequis : Rust stable (`rustup`), Node 24 LTS (`.nvmrc`). Testé sur macOS. Une CI Linux,
macOS et Windows est configurée (`.github/workflows/ci.yml`) mais n'a pas encore tourné : le
dépôt n'était pas encore sur GitHub.

```bash
npm install          # dépendances + branche le hook git pre-commit
npm run tauri dev    # lance l'application
npm run check        # tout le filet : garde-fous, fmt, clippy, tests Rust, crash réel, types, eslint, vitest
```

Exécutable macOS (Apple Silicon) : `npm run tauri build -- --bundles app,dmg` produit
`Organizer.app` et `Organizer_0.0.0_aarch64.dmg` dans `target/release/bundle/`. Non signé :
au premier lancement, clic droit → Ouvrir.

Pour essayer sans risque : **« Créer un dossier de démo en désordre »** dans l'app. Il crée,
dans un dossier temporaire, un faux bureau reproductible (factures, captures, photos, un dépôt
git, un `node_modules`, un fichier caché et des fichiers piégés dont le nom donne des ordres).

## Ce que fait l'application

| Onglet | Ce qu'il fait |
|---|---|
| Ranger | aperçu « avant → après » par type (factures, captures, photos, documents…), raison de chaque déplacement, décocher, corriger une destination, appliquer, annuler |
| Nouveaux fichiers | surveille le dossier : chaque fichier arrivé est proposé (téléchargements en cours `.crdownload`, `.part`… ignorés) — rien ne bouge sans clic |
| Dossiers oubliés | dossiers dont rien n'a servi depuis N ans (date d'accès ou de modification, la source est affichée) → garder, archiver en `.zip` vérifié, ou corbeille |
| Doublons | taille, puis empreinte, puis comparaison octet par octet ; on garde le plus ancien, les copies vont à la corbeille après confirmation et seulement si les politiques l'acceptent |
| Documents sensibles | IBAN (clé mod 97), cartes (Luhn), clés et secrets → proposés dans « Documents sensibles/ » |
| Espace disque | ce qui prend de la place, mesuré (pas estimé) |
| Recherche | locale, par mots et rapprochements de sens (énergie → électricité, EDF, facture → invoice…), aucune requête réseau |
| Règles et apprentissage | règles « nom contient + extension → dossier » ; chaque correction devient un exemple, les fichiers qui lui ressemblent suivent |
| Santé | capteurs, processeur, mémoire, batterie, disques — en lecture seule |
| Bilan | ce qui a été rangé, archivé, mis à la corbeille ou annulé, mois par mois, calculé depuis le journal |

En ligne de commande, avec les **mêmes politiques** (`cargo run -p organizer-cli -- <commande>`) :
`plan`, `apply`, `apply --plan`, `undo`, `forgotten`, `duplicates`, `sensitive`, `disk`,
`search`, `demo`, `eval` (banc d'évaluation : précision mesurée sur le jeu de démo, comparée à
`eval/baseline.json`) et `mcp` (serveur MCP stdio pour un agent IA : outils **en lecture
seule**, toute proposition venant d'un agent est refusée par les politiques).

## Ce qui est garanti (et testé)

| Promesse | Comment |
|---|---|
| Rien ne bouge sans validation | l'aperçu est calculé sans toucher au disque ; seule la liste validée est appliquée |
| Jamais d'écrasement | déplacement par lien dur (refusé si la cible existe) puis retrait ; « (2) » sinon |
| Tout s'annule | journal écrit **avant** chaque action ; annulation fichier par fichier |
| Rien n'est perdu sur crash | reprise au démarrage ; testé en **tuant réellement** le processus en plein lot |
| Zones intouchables | système, `~/Library`, applications, dépôts git, `node_modules`, environnements virtuels, paquets macOS, bibliothèques Photos/Musique, fichiers cachés |
| Politiques non contournables | l'exécuteur n'accepte qu'un `ApprovedBatch` que seule la revue des politiques sait construire (test `compile_fail`) ; pas de corbeille avant 30 jours ni pour photos, papiers, code, sauvegardes |
| Course entre aperçu et exécution | identité (inode, taille, date) et contenu revérifiés au moment d'agir ; lien symbolique planté → refus |

Les entrées absurdes (dossier absent, `/`, `/System`, chemin relatif, `..`, rien de coché,
annuler sans rien à annuler, deuxième instance) donnent un message clair, jamais un plantage.

## La chaîne qui l'a construit

Méthode du cours : plan avant le code ([docs/PLAN.md](docs/PLAN.md)), modèle de menaces
([docs/THREATS.md](docs/THREATS.md)), comportements en Gherkin ([features/](features)),
incréments courts, tests d'abord, relecture par des agents à chaque incrément.

| Élément | OpenCode | Claude Code |
|---|---|---|
| Agents et droits | `.opencode/agent/` (architect, dev, reviewer, safety) | `.claude/agents/` |
| Règles | `AGENTS.md` → `CLAUDE.md` | `CLAUDE.md` |
| Commande | `/increment` | `/increment` |
| Hook après écriture | plugin `.opencode/plugin/checks.js` | `PostToolUse` dans `.claude/settings.json` |
| Skill de design | `.claude/skills/anti-slop-design` (Hallmark, MIT) | idem |
| Filet bloquant | `.githooks/pre-commit` → `npm run check` ; CI 3 OS configurée | idem |

Preuves dans [captures/](captures) : l'app en marche (01 à 04, puis 09 à 17 : santé, doublons
refusés par une politique, documents sensibles, espace disque, nouveaux fichiers, dossiers
oubliés, recherche, règles, bilan), le filet qui tourne (05), le hook qui refuse un commit
dangereux (06), l'historique par incrément (07), les failles trouvées par les agents
relecteurs puis corrigées (08).

## Ce qui n'est pas encore fait

- Pas de modèle de langage ni d'embeddings : le classement repose sur des règles, les
  règles de l'utilisateur et la ressemblance avec ses corrections. Aucun modèle n'a été
  téléchargé sans accord.
- Pas de niveaux d'autonomie : tout passe par un aperçu validé, toujours.
- Ventilateurs non pilotés : la santé de la machine est en lecture seule (aucun test
  n'écrit dans le matériel).
- Testé à la main sur macOS seulement ; la CI Linux et Windows est prête mais n'a pas encore tourné. Corbeille Windows
  désactivée volontairement (risque de suppression définitive sur clé USB).
