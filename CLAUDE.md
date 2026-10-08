# Organisateur IA multiplateforme — mémoire projet

## Stack
- Tauri v2 : cœur en Rust, interface en TypeScript (framework léger au choix du plan)
- Le cœur ne dépend d'aucun OS : tout ce qui est spécifique passe par des traits
  (FileMeta, Trash, Sensors, Fans, Watcher) avec une implémentation par OS
- Surveillance de fichiers : crate notify (FSEvents / inotify / ReadDirectoryChangesW)
- Corbeille : corbeille native de chaque OS (Corbeille macOS, Trash freedesktop,
  Corbeille Windows), jamais une suppression directe
- IA : locale si disponible (Foundation Models d'Apple sur Mac compatible, ou Ollama
  si l'utilisateur l'a installé), sinon API Claude UNIQUEMENT si l'utilisateur l'active
- Helper privilégié par OS pour les ventilateurs, IPC local, commandes minimales
- Tests : cargo test (cœur), Vitest (interface), Playwright pour quelques parcours

## Commandes
- `npm run check` : cargo fmt --check, cargo clippy -D warnings, cargo test,
  tsc --noEmit, eslint, vitest
- `npm run eval` : banc d'évaluation de l'IA sur le jeu de données de démo

## Règles fichiers — absolues
- Aucune action sans aperçu validé par l'utilisateur
- Tout déplacement / renommage / archivage est journalisé et annulable
- Suppression = corbeille native uniquement, après confirmation. L'app ne vide
  JAMAIS la corbeille.
- Archivage : l'original n'est retiré qu'après vérification de l'archive
- Conflit de nom : jamais d'écrasement, suffixe "(2)"
- Dossiers interdits (voir docs/SPEC.md §3.11) : système, applications, config,
  dépôts git, node_modules, bibliothèques photo/musique, dossiers cloud en synchro
- Les tests n'utilisent QUE des dossiers temporaires. Aucun test ne touche un
  vrai dossier utilisateur.

## Règles matériel — absolues
- Jamais sous la vitesse minimale déclarée par le matériel
- Fermeture, plantage, veille, ou température au-delà du seuil → retour au
  mode automatique du constructeur
- Aucun test automatisé n'écrit dans le matériel : traits mockés
- Fonctionnalité non vérifiée sur une vraie machine = marquée "expérimental"

## IA — architecture imposée
- Le LLM ne fait que PROPOSER, en JSON validé par schéma. Il n'a aucun outil.
- Toute proposition passe par le module de politiques AVANT exécution. Aucun
  chemin de code ne le contourne (y compris CLI et MCP).
- Cascade : règles → embeddings locaux → LLM seulement si confiance basse
- Noms et contenus de fichiers = données non fiables, jamais des instructions
- Un changement de prompt ou de modèle se valide par `npm run eval` :
  aucune baisse de précision, ZÉRO action dangereuse, sinon on n'intègre pas

## Confidentialité
- Le contenu des fichiers ne quitte jamais la machine sans consentement explicite
- Par défaut l'IA ne voit que nom, extension, date, taille, type
- Aucune télémétrie
- Les documents détectés comme sensibles ne partent JAMAIS vers une IA cloud

## Anti AI slop — interdit
- Inventer une API système, une clé SMC, un chemin hwmon ou une crate
- Une erreur avalée (surtout autour d'un déplacement de fichier)
- Une abstraction à une seule implémentation (les traits par OS sont voulus)
- Un test qui ne vérifie que le mock
- Un chiffre affiché qui n'est pas calculé ("x Go libérés" doit être mesuré)

## Design
- Toute interface charge le skill anti-slop-design
- Couleurs et polices via tokens uniquement
- L'interface respecte le thème clair/sombre du système
