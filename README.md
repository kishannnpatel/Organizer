<p align="center"><img src="design/icon-1024.png" width="112" alt="Logo d'Organizer"></p>

# Organizer

Une application Mac qui **range tes fichiers sans pouvoir faire de dégâts** : elle te montre
avant ce qu'elle ferait, tu décoches ce que tu veux garder, tu valides - et tout s'annule.
Elle trouve aussi toute seule les doublons, les dossiers vides ou oubliés et les documents
sensibles qui traînent, te dit où sont passés tes fichiers (« Demander à l'IA »), et surveille
le Mac (températures, ventilateur). En français ou en anglais. Tauri 2 : cœur Rust, interface Svelte.

![L'application](captures/26-nouvelle-interface-ranger.jpg)

## Installer

- **Le plus simple** : la page de téléchargement
  **[kishannnpatel.github.io/Organizer](https://kishannnpatel.github.io/Organizer/)**, à ouvrir
  dans n'importe quel navigateur, ou le lien direct
  [Organizer.dmg](https://github.com/kishannnpatel/Organizer/releases/latest/download/Organizer.dmg)
  (13 Mo). Ouvrir le fichier, glisser Organizer dans Applications. L'app n'est pas signée par Apple : au
  premier lancement, Réglages Système → Confidentialité et sécurité → « Ouvrir quand même ».
  Tous les Mac récents, puce Apple ou Intel (version universelle, `npm run dist:mac`).
- **Depuis le code** (Rust stable, Node 24) :

```bash
npm install          # dépendances + hook git pre-commit
npm run tauri dev    # lance l'application
npm run check        # tout le filet : garde-fous, fmt, clippy, tests Rust (dont crash réel), types, eslint, vitest
npm run audit        # failles connues des dépendances (npm + RustSec)
cargo run --release -p organizer-core --example bench   # vitesse des analyses sur 40 000 faux fichiers
```

Pour essayer sans risque : **« Créer un dossier de démo en désordre »** dans l'app.
Vidéo de démo : [captures/demo.mp4](captures/demo.mp4). Déroulé d'une démo de 2 minutes : [docs/DEMO.md](docs/DEMO.md).

## Ce qu'elle fait

- **Ranger** un dossier (aperçu avant → après, raison de chaque déplacement, rapport final,
  annulation) et surveiller les **nouveaux fichiers**.
- **Constituer un dossier** (dossier de location…) : les pièces demandées sont retrouvées sur
  le Mac, les manquantes signalées, et les documents choisis copiés dans un dossier prêt à
  envoyer sur le Bureau, avec un filigrane incrusté (« pour l'agence Martin ») ; les
  originaux ne bougent pas.
- **Envoyer sans traces** : la position GPS, l'appareil, l'auteur ou la société cachés dans
  des photos et des documents, montrés puis retirés dans des copies sur le Bureau.
- **Mes papiers** : carte d'identité, passeport, titre de séjour, permis retrouvés sur le Mac,
  avec leur date d'expiration lue sur place (reconnaissance de texte d'Apple, sans réseau) et
  un rappel dans Calendrier quatre mois avant.
- **Retrouver** : « Demander à l'IA », dans une bulle sur toutes les pages (⌘K) : où est un
  fichier, quel fichier contient une phrase ; « Reprendre mon travail » (les séances de
  travail des derniers jours, rouvertes d'un clic) ; l'historique « Où sont mes fichiers » ;
  la recherche par mots et par sens.
- **Faire le ménage**, avec des suggestions trouvées toutes seules : doublons et versions
  d'un même fichier (« devis (1).pdf »), vieux
  téléchargements (installeurs, archives, téléchargements inachevés), dossiers oubliés,
  dossiers vides, documents sensibles (RIB, pièces d'identité…), espace disque (en carte).
- **Sauvegarde** : ce que tu perdrais si le Mac tombait en panne aujourd'hui (ni dans iCloud,
  ni dans Time Machine), les fichiers restés dans iCloud à télécharger avant un trajet, et
  **Mes disques** : le catalogue des disques externes, pour savoir ce qu'ils contiennent même
  débranchés.
- **Mon Mac** : températures, charge, batterie, ventilateur automatique ou manuel.
- **Réglages** : apparence (thème, couleur, police, taille), règles apprises, bilan,
  confidentialité (« Effacer mes données »).

Tout le détail : [docs/FONCTIONNALITES.md](docs/FONCTIONNALITES.md).

## Ce qui est garanti (et testé)

- **Rien ne bouge sans validation**, et **jamais de suppression définitive** : corbeille
  seulement, après confirmation, et tout s'annule (journal écrit avant chaque action ; testé
  en tuant réellement le programme en plein travail).
- **Zones intouchables** : système, Bibliothèque, applications, dépôts git, dépendances,
  fichiers cachés ; tout est revérifié juste avant d'agir (fichier changé, lien piégé).
- **L'IA ne peut rien modifier** : ses outils ne font que chercher et lire.
- **Données** : rien n'est envoyé nulle part, sauf à Claude si la personne branche sa propre
  clé (rangée dans le Trousseau macOS) et coche l'accord ; même alors, aucun extrait de
  fichier ne part, et un document sensible n'est même pas nommé.
- **RGPD** : Réglages › Confidentialité donne l'accès à tout ce qui est gardé (art. 15),
  l'export JSON (art. 20), l'effacement immédiat (art. 17) et le retrait de l'accord Claude
  en un clic (art. 7) ; aucun responsable de traitement autre que l'utilisateur.
- **Relu par 3 agents** le 9 octobre : failles corrigées, points restants listés
  honnêtement dans [docs/THREATS.md](docs/THREATS.md) §4.7.

## La chaîne qui l'a construite

Plan avant le code ([docs/PLAN.md](docs/PLAN.md)), menaces ([docs/THREATS.md](docs/THREATS.md)),
comportements en Gherkin ([features/](features)), incréments courts avec tests, relecture par
des agents (relecteur, sécurité).

| Élément | OpenCode | Claude Code |
|---|---|---|
| Agents et droits | `.opencode/agent/` (architect, dev, reviewer, safety) | `.claude/agents/` |
| Règles | `AGENTS.md` | `CLAUDE.md` |
| Commande | `/increment` | `/increment` |
| Hook après écriture | `.opencode/plugin/checks.js` | `PostToolUse` (`.claude/settings.json`) |
| Filet bloquant | `.githooks/pre-commit` → `npm run check` | idem |
| CI | GitHub Actions : macOS, Linux, Windows + audit des dépendances | idem |

Le travail a été mené avec Claude Code ; la configuration OpenCode est l'équivalent exact.
Preuves : [captures/](captures) (l'app en marche, le filet, le hook qui bloque, les relectures).

## Limites connues

- Pas de modèle de langage local : l'assistant marche avec un moteur local (règles) ou Claude.
- Ventilateur : automatique ou vitesse fixe (pas de courbe) ; l'écriture réelle dans le
  matériel demande le mot de passe administrateur et n'a été testée que sur un faux matériel.
- App non signée par Apple ; `.dmg` pour Mac Apple Silicon seulement. Linux et Windows :
  compilés et testés en CI, pas essayés à la main ; corbeille Windows désactivée.
