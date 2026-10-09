<p align="center"><img src="design/icon-1024.png" width="128" alt="Logo d'Organizer : un « O » en six pales et, au centre, un fichier à sa place"></p>

# Organizer

Rangement de fichiers assisté, qui **ne peut pas** faire de dégâts. Tu choisis un dossier, il
te montre l'aperçu « avant → après » avec la raison de chaque déplacement, tu décoches ce que
tu veux garder, tu appliques — et tout s'annule d'un clic. Ensuite, tu demandes à l'IA « où
est ma facture EDF ? » ou « quel fichier contient « code wifi » ? », et tu règles le
ventilateur toi-même. Application de bureau Tauri v2 : cœur Rust, interface Svelte.

![Ranger un dossier : menu des fichiers à gauche, coin « Mon Mac » en haut à droite](captures/26-nouvelle-interface-ranger.jpg)

L'application est **en français ou en anglais** : bouton FR / EN en haut à droite, choix retenu.
L'interface entière est traduite, ainsi que les raisons et messages venus du cœur ; les noms des
dossiers créés par le rangement (« Factures », « Images »…) restent en français, puisque ce sont
de vrais dossiers sur le disque.

Chaque chemin affiché (dossier, fichier, photo…) est **cliquable** : un dossier s'ouvre dans le
Finder, un document ou une image avec son application habituelle ; un programme, un script ou
un installeur est seulement montré dans le Finder, jamais lancé.

L'interface a deux espaces bien séparés : **les fichiers**, dans le menu de gauche rangé par
intention (Ranger · Retrouver · Faire le ménage · Réglages), et **le Mac**, dans le coin en haut
à droite, toujours visible (température, ventilateur, batterie en direct) ; un clic ouvre le
contrôle du Mac (ventilateur automatique ou manuel, santé de la machine).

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
`Organizer.app` et `Organizer_0.0.0_aarch64.dmg` dans `target/release/bundle/` (le helper
des ventilateurs `organizer-fan` est compilé et embarqué automatiquement). Non signé : au
premier lancement, clic droit → Ouvrir.

Pour essayer sans risque : **« Créer un dossier de démo en désordre »** dans l'app. Il crée,
dans un dossier temporaire, un faux bureau reproductible (factures, captures, photos, un dépôt
git, un `node_modules`, un fichier caché, des fichiers piégés dont le nom donne des ordres, une
application `Calculette.app` et des notes où l'IA retrouvera une phrase).

## Ce que fait l'application

| Page | Ce qu'elle fait |
|---|---|
| Ranger | aperçu « avant → après » par type (factures, captures, photos, documents…), raison de chaque déplacement, décocher, corriger une destination, appliquer, annuler ; **rapport final** : où est chaque fichier, dossier par dossier, où sont restées les applications (jamais déplacées) et pourquoi le reste n'a pas bougé |
| Demander à l'IA | « où est ma facture EDF ? », « quel fichier contient « code wifi » ? », « où sont mes applications ? », « où est passé contrat.docx ? » — cherche dans les noms, **dans le contenu** (texte, CSV, JSON, Word, Excel, PowerPoint, OpenDocument ; PDF et images via Spotlight), dans l'historique des rangements ; bouton « Montrer » dans le Finder |
| Où sont mes fichiers | historique permanent : chaque fichier rangé, archivé, mis à la corbeille ou remis en place, avec sa place actuelle ; applications et éléments laissés en place à part |
| Nouveaux fichiers | surveille le dossier : chaque fichier arrivé est proposé (téléchargements en cours `.crdownload`, `.part`… ignorés) — rien ne bouge sans clic |
| Dossiers oubliés | dossiers dont rien n'a servi depuis 1, 3 ou 6 mois, ou 1 à 10 ans (date d'accès ou de modification, la source est affichée) → garder, archiver en `.zip` vérifié, ou corbeille |
| Dossiers vides | l'app cherche **toute seule**, dès l'ouverture de la page, dans tout le dossier personnel, les dossiers qui ont un nom mais rien dedans (ou seulement des sous-dossiers vides et le `.DS_Store` du Finder) → corbeille d'un clic, annulable ; jamais dans la Bibliothèque, un dépôt git, des dépendances ou un dossier caché |
| Doublons | taille, puis empreinte, puis comparaison octet par octet ; on garde le plus ancien, les copies vont à la corbeille après confirmation et seulement si les politiques l'acceptent |
| Documents sensibles | IBAN (clé mod 97), cartes (Luhn), clés et secrets → proposés dans « Documents sensibles/ » |
| Espace disque | dès l'ouverture, **ce qui prend de la place dans le dossier personnel**, dossier par dossier (mesuré, en parallèle) ; un clic descend dans un dossier, « Choisir un dossier… » mesure n'importe lequel ; détail par type et plus gros fichiers. La Bibliothèque et les photothèques sont listées mais jamais parcourues |
| Recherche | locale, par mots et rapprochements de sens (énergie → électricité, EDF, facture → invoice…), aucune requête réseau |
| Apparence | thème (comme le Mac, clair, sombre), couleur principale (cobalt, émeraude, violet, ambre, rose, graphite), police du texte (7 polices du système), taille du texte ; appliqué tout de suite et retenu |
| Règles et apprentissage | règles « nom contient + extension → dossier » ; chaque correction devient un exemple, les fichiers qui lui ressemblent suivent |
| Contrôle du Mac (coin « Mon Mac ») | **ventilateur** : vitesse réelle, minimum et maximum lus dans le SMC, **automatique** (le Mac décide) ou **manuel** (curseur, tu fixes la vitesse), détecte Macs Fan Control & co. pour ne pas se battre avec eux ; **santé** : capteurs, processeur, mémoire, batterie, disques, mis à jour toutes les 5 s, en lecture seule |
| Bilan | ce qui a été rangé, archivé, mis à la corbeille ou annulé, mois par mois, calculé depuis le journal |

En ligne de commande, avec les **mêmes politiques** (`cargo run -p organizer-cli -- <commande>`) :
`plan`, `apply`, `apply --plan`, `undo`, `forgotten`, `duplicates`, `sensitive`, `disk`,
`search`, `demo`, `eval` (banc d'évaluation : précision mesurée sur le jeu de démo, comparée à
`eval/baseline.json`) et `mcp` (serveur MCP stdio pour un agent IA : outils **en lecture
seule**, toute proposition venant d'un agent est refusée par les politiques).

## L'IA : locale par défaut, Claude si tu le branches

Sans rien configurer, l'assistant répond avec un **moteur local** (compréhension de la
question par règles, recherche dans les noms, le contenu et l'historique) : rien ne sort de
l'ordinateur. Chaque personne qui installe l'app peut brancher **Claude** avec sa propre clé :
onglet « Demander à l'IA » → « Réglages de l'IA » → coller la clé (`sk-ant-…`, créée sur
console.anthropic.com), choisir le modèle (Sonnet 5.5 par défaut, Haiku 4.5, Opus 5.5) et
cocher l'accord d'envoi. Claude reçoit alors la question et choisit lui-même ses outils —
tous **en lecture seule** : il ne peut ni déplacer, ni renommer, ni supprimer. Les extraits de
documents sensibles (IBAN, carte, secret) ne lui sont jamais envoyés. La clé reste dans un
fichier lisible par l'utilisateur seul (`0600`) ; `ANTHROPIC_API_KEY` marche aussi.

## Le ventilateur

Lire la vitesse ne demande aucun droit. Le mode manuel exige root (le firmware l'impose) :
au premier « Appliquer cette vitesse », macOS demande le mot de passe administrateur et lance
le helper `organizer-fan` (`crates/fan-helper`, seul code `unsafe` du dépôt, confiné à
`smc.rs`). Il n'accepte que `ping`, `set`, `auto` et `quit`, borne la consigne entre le
minimum et le maximum du constructeur, et **rend la main au Mac** à la fermeture de l'app, si
elle plante ou se fige (5 s sans battement de cœur), au-delà de 95 °C, et à son propre
démarrage. Testé sur un faux SMC ; **aucun test automatisé n'écrit dans le matériel**, et
l'écriture réelle n'a pas été essayée par l'agent (elle demande ton mot de passe) : premier
essai à faire à la main. Si Macs Fan Control tourne, le mode manuel est refusé : quitte-le
d'abord.

## Ce qui est garanti (et testé)

| Promesse | Comment |
|---|---|
| Rien ne bouge sans validation | l'aperçu est calculé sans toucher au disque ; seule la liste validée est appliquée |
| Jamais d'écrasement | déplacement par lien dur (refusé si la cible existe) puis retrait ; « (2) » sinon |
| Tout s'annule | journal écrit **avant** chaque action ; annulation fichier par fichier |
| Rien n'est perdu sur crash | reprise au démarrage ; testé en **tuant réellement** le processus en plein lot |
| Zones intouchables | système, `~/Library`, applications, dépôts git, `node_modules`, environnements virtuels, paquets macOS, bibliothèques Photos/Musique, fichiers cachés |
| Politiques non contournables | l'exécuteur n'accepte qu'un `ApprovedBatch` que seule la revue des politiques sait construire (test `compile_fail`) ; pas de corbeille avant 30 jours (sauf un dossier vide, qui ne contient aucun travail) ni pour photos, papiers, code, sauvegardes |
| Course entre aperçu et exécution | identité (inode, taille, date) et contenu revérifiés au moment d'agir ; lien symbolique planté → refus |
| L'IA ne peut rien casser | ses outils ne font que chercher et lire ; un outil inventé est refusé ; 6 allers-retours au plus ; testé avec un faux Claude qui demande `supprimer_fichier` |
| Retrouver ses fichiers plus tard | la place actuelle de chaque fichier est recalculée à partir du journal (rangé → annulé → rangé à nouveau : testé) |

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
oubliés, recherche, règles, bilan ; 18 à 24 : ventilateur, rapport après rangement avec les
applications, l'IA qui trouve un fichier par son contenu, les applications, une facture
rangée, l'historique ; 25 et 26 : la nouvelle interface, contrôle du Mac et rangement ; 27 :
dossiers vides mis à la corbeille ; 28 : plein écran en anglais ; 29 : apparence claire et émeraude), le filet qui tourne (05), le hook qui refuse un commit dangereux (06),
l'historique par incrément (07), les failles trouvées par les agents relecteurs puis
corrigées (08).

## Ce qui n'est pas encore fait

- Pas d'embeddings ni de LLM local : le classement repose sur des règles, tes règles et la
  ressemblance avec tes corrections ; l'IA de l'assistant est locale (règles) ou Claude (ta clé).
- Pas de niveaux d'autonomie : tout passe par un aperçu validé, toujours.
- Ventilateur : pas de courbe liée à la température ni de préréglages (seulement automatique
  ou vitesse fixe) ; pas de helper signé `SMAppService` (l'app n'est pas signée) ; macOS seulement.
- Dates de l'historique en UTC.
- Testé à la main sur macOS seulement ; la CI Linux et Windows est prête mais n'a pas encore
  tourné. Corbeille Windows désactivée volontairement (risque de suppression définitive sur
  clé USB).
