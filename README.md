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

Preuves dans [captures/](captures) : l'app en marche (01 à 04), le filet qui tourne (05), le
hook qui refuse un commit dangereux (06), l'historique par incrément (07), les failles
trouvées par les agents relecteurs puis corrigées (08).

## Ce qui n'est pas encore fait

Le plan complet compte 24 incréments ; ceux-ci sont livrés : socle, scan et zones interdites,
exécuteur/journal/annulation/reprise, corbeille et archivage vérifié, politiques, interface.
Restent notamment : moteur IA (embeddings, LLM), surveillance des nouveaux fichiers, dossiers
oubliés, recherche, CLI, serveur MCP, santé de la machine, ventilateurs. Corbeille Windows
désactivée volontairement (risque de suppression définitive sur clé USB).
