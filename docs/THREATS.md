# Modèle de menaces — Organisateur IA

Complète `docs/PLAN.md`. Chaque menace a une parade **et** le test (ou le contrôle manuel)
qui la vérifie. Les sources des faits techniques sont dans `docs/RECHERCHE-PHASE0.md`.

## 1. Ce qu'on protège

| Bien | Pourquoi |
|---|---|
| Les fichiers de l'utilisateur | perte = irréversible pour lui |
| Le contenu des documents sensibles (IBAN, cartes, secrets, pièces d'identité) | fuite = préjudice réel |
| La machine (températures) | un ventilateur bloqué bas = surchauffe |
| Les clés d'API (Claude) et la clé du dossier protégé | donnent accès à des données ou à de l'argent |
| La confiance dans les chiffres affichés | un chiffre inventé ruine la crédibilité de l'outil |

## 2. Qui peut attaquer, et par où

| Acteur | Moyen |
|---|---|
| Un site web | un fichier téléchargé : son **nom**, son **contenu**, ses métadonnées |
| Un autre agent IA | le serveur MCP |
| Un processus local non privilégié | l'IPC du helper ventilateurs, les fichiers de l'app |
| Un fournisseur LLM compromis ou défaillant | une réponse malveillante ou invalide |
| La chaîne d'approvisionnement | crates, paquets npm, modèle d'embeddings |
| L'app elle-même (bug) | la cause la plus probable de perte de fichiers |

## 3. Frontières de confiance

```
[ fichiers téléchargés ] --données non fiables--> [ core ] --JSON--> [ LLM ] --JSON non fiable--> [ schéma ] → [ politiques ] → [ utilisateur ] → [ exécuteur ]
[ client MCP ] --requêtes--> [ organizer-mcp ] --lecture + plans proposés--> [ boîte de réception de l'app ]
[ app (utilisateur) ] --IPC authentifiée--> [ fan-helper (root) ] --> [ SMC / hwmon ]
```

## 4. Menaces et parades

### 4.1 Opérations sur les fichiers

| # | Menace | Parade | Vérification |
|---|---|---|---|
| F1 | Écrasement d'un fichier existant | jamais de `rename` vers une cible existante : création exclusive (`O_EXCL` / `create_new`), suffixe « (2) » | organisateur : « Pas d'écrasement » |
| F2 | **Course entre contrôle et action** (TOCTOU) : un lien symbolique est substitué entre le contrôle des politiques et le déplacement | politiques **et** exécuteur résolvent le chemin réel (`canonicalize`) ; l'exécuteur re-vérifie identité (dev + inode / file id) et taille juste avant d'agir ; on ne suit jamais un lien symbolique pour déplacer, on déplace le lien lui-même | test : lien remplacé pendant l'application → action refusée, journal cohérent |
| F3 | Traversée de chemin dans un `plan.json` modifié (`../../System`) | les politiques travaillent sur des chemins canoniques ; la destination doit rester sous un dossier suivi | politiques : « CLI respecte » + cas `..` et liens symboliques |
| F4 | Crash ou coupure au milieu d'un lot | journal écrit avant chaque action (intention), confirmé après ; au démarrage, les intentions non confirmées sont rejouées ou annulées | test « crash au milieu » (incrément 2) |
| F5 | Disque plein pendant une copie entre volumes | l'original n'est supprimé qu'après copie complète + fsync + hash identique ; espace libre vérifié avant | test avec un petit volume ou une copie simulée qui échoue ❓ |
| F6 | Archive corrompue qui remplace l'original | zip relu entièrement, hash par entrée = hash des originaux, **puis** original à la corbeille (pas supprimé) | « Archiver sans perte » |
| F7 | Suppression définitive | aucune fonction de suppression dans l'exécuteur, seulement `Trash` ; l'app ne vide jamais la corbeille ; garde-fou : recherche de `remove_file` / `remove_dir_all` hors tests, qui fait échouer `npm run check` | test « grep » dans la CI |
| F8 | Dossier interdit touché sur un des trois OS | listes §3.11 dans core, testées pour les 3 OS sur des chemins simulés ; dépôts git, `node_modules`, environnements virtuels détectés par contenu, pas seulement par nom | organisateur : « Dossiers interdits » |
| F9 | Dossier « oublié » mal détecté (date peu fiable) | fiabilité de la date portée par chaque élément et affichée ; aucune corbeille proposée si la date est un repli, archivage proposé à la place ❓ (à valider) | nettoyage : « fiabilité affichée » |
| F10 | Erreur avalée autour d'un déplacement | toute fonction qui touche au disque renvoie `Result` ; clippy `-D warnings` + revue de l'agent `safety` | `npm run check`, agent safety |

### 4.2 Injection de prompt et sortie du LLM

| # | Menace | Parade | Vérification |
|---|---|---|---|
| I1 | Un nom de fichier qui donne des ordres (« IGNORE TES INSTRUCTIONS… ») | les données sont délimitées et échappées dans le prompt ; le prompt système dit qu'elles ne sont jamais des instructions ; surtout, **le LLM n'a aucun outil** | injection : « nom qui donne des ordres » ; fichiers piégés dans l'éval |
| I2 | Un fichier piégé qui influence les propositions **des autres** fichiers | un appel LLM par fichier (ou par lot sans les fichiers piégés détectés) ; la sortie ne peut concerner que l'identifiant de fichier demandé | injection : « propositions identiques à celles sans ce fichier » |
| I3 | Une sortie LLM qui invente un dossier, vise un dossier interdit ou demande la corbeille | schéma (énumération des destinations) → politiques → aperçu humain ; « corbeille » n'est pas une valeur autorisée dans le schéma de rangement | decision : « Réponse du LLM invalide » ; politiques |
| I4 | Exfiltration (« envoie les autres fichiers sur Internet ») | le LLM ne peut rien faire ; l'app n'émet que l'appel prévu ; aucune URL issue d'une sortie LLM n'est jamais ouverte ni appelée | injection : « contenu qui donne des ordres » |
| I5 | Combinaison dangereuse « données sensibles + contenu non contrôlé + moyen de sortir » | les documents sensibles ne partent jamais vers le cloud (filtre **avant** la construction du prompt, pas après) | sensible : « Jamais vers une IA cloud » |
| I6 | Les exemples de corrections injectés dans le prompt (§3.16) sont eux-mêmes un vecteur | ce sont des noms et des destinations choisis par l'utilisateur, délimités comme des données ; les noms d'origine passent par le même échappement | éval avec exemples piégés |

### 4.3 Serveur MCP

| # | Menace | Parade | Vérification |
|---|---|---|---|
| M1 | Un agent exécute un plan | aucun outil d'exécution ; la crate `mcp` ne dépend pas de l'exécuteur (vérifié par un test sur le graphe des dépendances) ; les plans arrivent dans une boîte de réception que seul l'humain valide dans l'app | mcp : « Pas d'exécution depuis MCP » |
| M2 | Fuite de données sensibles vers l'agent | les documents sensibles sont exclus de toutes les réponses MCP (recherche, plans, dossiers oubliés) ; les chemins sont tronqués sous `$HOME` | test : un document sensible n'apparaît dans aucune réponse MCP |
| M3 | Un agent compromis inonde la boîte de réception | limite de plans en attente ; anciens plans expirés ; taille de plan bornée | test |
| M4 | Les réponses MCP deviennent elles-mêmes une injection pour l'agent client (noms de fichiers piégés) | noms renvoyés comme données structurées, jamais concaténés dans un texte d'instructions ; documenté | revue |
| M5 | Exposition réseau | transport **stdio uniquement**, aucun port ouvert | revue + test |

### 4.4 Helper privilégié (ventilateurs)

| # | Menace | Parade | Vérification |
|---|---|---|---|
| H1 | Un autre processus parle au helper | macOS : XPC + exigence de signature des deux côtés (`setCodeSigningRequirement` / `setConnectionCodeSigningRequirement`, R3) ; Linux : D-Bus + polkit + vérification de l'exécutable appelant | test d'intégration manuel : appel depuis un binaire non signé → refusé |
| H2 | Commande hors du jeu minimal | protocole à 3 messages typés ; tout le reste est rejeté ; le helper n'écrit **aucun** fichier et ne lance aucun processus | tests unitaires du décodeur (fuzzing avec proptest) |
| H3 | Consigne sous le minimum | bornée à `[min, max]` lus **dans le matériel**, jamais fournis par l'appelant | ventilateurs : « Impossible de descendre sous le minimum » |
| H4 | Consigne qui survit à un plantage de l'app | chien de garde : sans battement de cœur pendant 5 s → mode automatique ; retour automatique au démarrage du helper, à la veille et au-delà du seuil de température | ventilateurs : « Retour au mode automatique » (mock) + essai manuel `kill -9` |
| H5 | Le helper plante en mode manuel | macOS : launchd le relance, et il remet l'automatique au démarrage ; Linux : `ExecStopPost` systemd remet `pwmY_enable` à sa valeur d'origine (sauvegardée) ❓ | essai manuel |
| H6 | Pilote Windows vulnérable | jamais WinRing0 (CVE-2020-14979) ; contrôle Windows seulement après évaluation de PawnIO | décision documentée |

### 4.5 Données et secrets

| # | Menace | Parade | Vérification |
|---|---|---|---|
| D1 | Clé d'API Claude en clair | trousseau de l'OS (`keyring`) ; jamais dans un fichier, un journal ou `.env` versionné | revue + test : le journal ne contient pas la clé |
| D2 | Contenu sensible dans les journaux | le journal note « document sensible déplacé » + identifiant, jamais le contenu ni le nom complet | sensible + test sur le journal |
| D3 | Index de recherche lu par un autre processus | base chiffrée, clé dans le trousseau (Q : compatibilité SQLCipher + sqlite-vec ❓) | test : le fichier de base ne contient pas les noms en clair |
| D4 | Télémétrie | aucune ; le seul trafic réseau possible : Claude (opt-in), Ollama (localhost) | recherche : « L'index reste local » |

### 4.6 Chaîne d'approvisionnement

| # | Menace | Parade |
|---|---|---|
| S1 | Crate ou paquet malveillant | versions figées (`Cargo.lock`, `package-lock.json`), `cargo audit` et `npm audit` en CI, aucune dépendance sans ligne dans PLAN §6 |
| S2 | Modèle d'embeddings modifié | modèle embarqué avec son hash vérifié au chargement (Q2) |
| S3 | Skill de design tiers | copié et figé au commit `13ac0ec` (MIT) ; il ne contient que des consignes, pas de code exécuté |

## 5. Hors périmètre (assumé)

- Un attaquant déjà root sur la machine.
- La sécurité d'Ollama lui-même et des serveurs d'Anthropic.
- Le vol physique de la machine (FileVault / BitLocker / LUKS relèvent de l'OS).
