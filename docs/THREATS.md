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
| F11 | Un clic sur un chemin affiché lance un programme piégé (`.app`, script sans extension, `.fileloc`, alias, `.mobileconfig`…) | **liste blanche** : `open_path` n'ouvre que les dossiers ordinaires et les documents d'extension connue (pdf, txt, docx, jpg…) sans bit d'exécution ; tout le reste, et les liens, est seulement montré dans le Finder (`open -R`) ; chemin absolu et existant exigé | relecture du 9 octobre (script `#!/bin/sh` sans extension ouvert par Terminal) : corrigé |
| F12 | Un dossier « vide » mis à la corbeille alors qu'il ne l'est plus | seuls les dossiers sans aucun fichier (hors `.DS_Store`, `.localized`, `Thumbs.db`, `desktop.ini`) échappent au délai de 30 jours ; l'exécuteur remesure le contenu juste avant d'agir | politiques : dossier vide accepté, dossier récent plein refusé |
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

**Assistant « Demander à l'IA » (livré le 2026-10-09)** — il répond à « où est tel fichier »
et « quel fichier contient « … » ».

| # | Menace | Parade | Vérification |
|---|---|---|---|
| I7 | Claude, lisant un nom ou un contenu piégé, tente d'agir | ses seuls outils cherchent et lisent (`chercher_par_nom`, `chercher_dans_le_contenu`, `historique_des_rangements`, `applications`) ; un outil inconnu est refusé ; aucune fonction de l'exécuteur n'est atteignable depuis `assistant` ; 6 allers-retours au plus | `crates/core/tests/assistant.rs` : outil `supprimer_fichier` refusé, fichier intact ; boucle coupée à 6 |
| I8 | Envoi de données à Anthropic sans le vouloir | moteur local par défaut ; Claude seulement avec **la clé de l'utilisateur et la case d'accord cochée** ; seuls partent la question et des chemins : **aucun extrait de contenu** (Claude connaît déjà le texte cherché) | test UI : clé enregistrée sans accord → moteur local |
| I9 | Document sensible révélé au modèle (extrait, chemin, ou oracle « contient-il ce numéro ? ») | une trouvaille dont le contenu (`detect`) **ou le chemin** (`detect`, `sensitive_name` : IBAN dans le nom, « fiche de paie »…) est sensible n'est ni nommée ni décrite : Claude reçoit seulement leur **nombre** | test : la requête envoyée ne contient ni l'IBAN ni le nom `rib.txt` |
| I10 | Spotlight renvoie des fichiers de zones interdites | chaque résultat repasse par les règles (§3.11) et par la détection par contenu de **tous** ses dossiers parents (dépôt git, dépendances, environnement virtuel, paquet) | test : résultats dans `.git`/caché écartés |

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

**Ce qui est livré le 2026-10-09 (écart assumé avec H1 et H5)** : l'application n'est pas
signée, donc ni `SMAppService` ni XPC avec exigence de signature. À la place :

| # | Parade livrée | Vérification |
|---|---|---|
| H1' | le helper (`crates/fan-helper`, seul crate où `unsafe` est permis, confiné à `smc.rs`) est lancé en root par `osascript … with administrator privileges`. Root lance **une copie installée par root** dans `/Library/PrivilegedHelperTools` (non modifiable par l'utilisateur) après avoir comparé son SHA-256 (`/sbin/sha256`) à l'empreinte inscrite dans l'app à la compilation (`build.rs`) ; sinon la copie est retirée et rien n'est lancé. Il **se connecte** à l'app sur `127.0.0.1` (port aléatoire) ; authentification **dans les deux sens** avec deux jetons de 32 octets d'un fichier `0600` lu sans suivre de lien (`O_NOFOLLOW`, 256 octets au plus), effacés après usage ; un intrus sur le port est ignoré, l'app continue d'attendre le vrai helper ; lignes bornées des deux côtés. **Risque résiduel** : l'app elle-même (non signée, dans `/Applications`) reste modifiable par l'utilisateur ; un programme malveillant qui la remplace peut demander le mot de passe à sa place, comme il pourrait le faire avec son propre dialogue. Seule une signature Apple + `SMAppService` fermerait ce point | tests : intrus ignoré puis vrai helper accepté ; jetons distincts exigés ; lien refusé ; commande root vérifiée |
| H2' | quatre commandes texte (`ping`, `set <id> <tr/min>`, `auto`, `quit`), tout le reste refusé ; le helper n'écrit aucun fichier | test `only_the_four_commands_are_understood` |
| H4' | lecture bloquante de 5 s : sans battement de cœur (envoyé chaque seconde), connexion fermée, erreur ou fin → mode automatique, puis arrêt ; SIGTERM, SIGINT, SIGHUP ignorés (le helper ne meurt pas en laissant le manuel) ; `auto()` remet **chaque** ventilateur (nombre lu au départ, 3 essais) puis `Ftst=0` ; `Drop` du contrôleur → automatique ; au démarrage du helper → automatique ; au-delà de 95 °C → automatique ; interface muette 60 s → automatique ; à la fermeture de l'app → automatique ; « Automatique » relance un helper si un ventilateur est resté en manuel ; JSON du helper toujours valide (`null` pour une valeur non finie, échappement complet) | tests sur un faux SMC (`fans.rs`) ; aucun test n'écrit dans le vrai SMC |
| H7 | Deux pilotes se disputent le ventilateur | le mode manuel est refusé tant que Macs Fan Control, TG Pro ou smcFanControl tournent | constaté sur la machine de dev (Macs Fan Control détecté) |

Reste vrai : un `kill -9` du helper en mode manuel laisse la consigne jusqu'à la prochaine
veille (macOS remet `Ftst` à zéro) ou au prochain passage par l'app. **L'écriture réelle dans le
SMC n'a pas été essayée par l'agent** (elle demande le mot de passe administrateur) : premier
essai à faire à la main, ventilateur à l'oreille.

### 4.5 Données et secrets

| # | Menace | Parade | Vérification |
|---|---|---|---|
| D1 | Clé d'API Claude en clair | **Trousseau macOS** (Gestionnaire d'identification sous Windows) via `keyring` ; sous Linux, fichier `0600`. Une ancienne clé en fichier est reprise dans le trousseau puis le fichier est vidé. Jamais dans le journal, jamais renvoyée à l'interface (seuls ses 4 derniers caractères) ; « Oublier la clé » et « Effacer mes données » la retirent | tests sur un faux trousseau (`crates/os/src/secret.rs`) ; aucun test ne touche le vrai trousseau |
| D5 | L'utilisateur exerce ses droits RGPD (accès, portabilité, effacement, retrait du consentement) | Réglages › Confidentialité : section « Tes droits (RGPD) » ; « Exporter mes données » (JSON lisible, créé sans écraser, clé jamais exportée) ; « Retirer mon accord d'envoi à Claude » ; liste de ce qui est gardé (journal, rapports, règles, réglages IA, clé) et « Effacer mes données » (journal vidé seulement si aucun lot n'est en cours ; fichiers vidés, jamais supprimés ; les fichiers rangés ne bougent pas) | test `forgetting_the_history_keeps_the_files_where_they_are` + test d'interface |
| D2 | Contenu sensible dans les journaux | le journal note « document sensible déplacé » + identifiant, jamais le contenu ni le nom complet | sensible + test sur le journal |
| D3 | Index de recherche lu par un autre processus | base chiffrée, clé dans le trousseau (Q : compatibilité SQLCipher + sqlite-vec ❓) | test : le fichier de base ne contient pas les noms en clair |
| D4 | Télémétrie | aucune ; le seul trafic réseau possible : Claude (opt-in), Ollama (localhost) | recherche : « L'index reste local » |

### 4.6 Chaîne d'approvisionnement

| # | Menace | Parade |
|---|---|---|
| S1 | Crate ou paquet malveillant | versions figées (`Cargo.lock`, `package-lock.json`), `cargo audit` et `npm audit` en CI (job `audit`, et `npm run audit` en local), aucune dépendance sans ligne dans PLAN §6. Au 2026-10-09 : 0 vulnérabilité ; 2 avertissements sur des dépendances indirectes de Tauri (proc-macro-error non maintenu, glib 0.18 « unsound » sous Linux, fonction non utilisée) |
| S2 | Modèle d'embeddings modifié | modèle embarqué avec son hash vérifié au chargement (Q2) |
| S3 | Skill de design tiers | copié et figé au commit `13ac0ec` (MIT) ; il ne contient que des consignes, pas de code exécuté |

### 4.7 Relecture du 9 octobre (agents `reviewer`)

Trois relectures indépendantes ont été lancées sur tout le code ajouté la nuit précédente (ventilateurs, assistant, actions de ménage). Ce qu'elles ont trouvé et ce qui en est fait :

| Trouvaille | Gravité | État |
|---|---|---|
| Helper root remplaçable par l'utilisateur | bloquante | corrigé (H1') |
| Premier essai réel (MacBook Pro M4) : le helper s'arrêtait avant de contacter l'app, car remettre en automatique un ventilateur qui l'était déjà est refusé tant que `Ftst` vaut 0 | bloquante | corrigé : rien n'est réécrit s'il est déjà en automatique ; le SMC est ouvert après la connexion, et toute erreur est affichée dans l'app |
| Port pris par un autre compte, authentification à sens unique | bloquante | corrigé (H1') |
| `auto()` dépendant d'une relecture, signaux, JSON invalide, fichier de jeton suivi | moyenne | corrigé (H4', H1') |
| Clic sur un script sans extension lancé par Terminal | haute | corrigé (F11) |
| Extraits et chemins sensibles envoyés à Claude, oracle | haute | corrigé (I8, I9) |
| « Effacer mes données » bloqué par un lot inachevé avant d'oublier la clé | basse | corrigé : clé et accord effacés en premier |
| Corbeille manuelle : `\` pris pour un séparateur sous macOS ; pas de seconde confirmation | moyenne | corrigé |
| Dossiers vides : parcours d'autres volumes (NAS) | basse | corrigé (`same_file_system`) |
| Recherche dans le contenu qui télécharge les fichiers iCloud « optimisés » | haute | **connu** : à filtrer par `CloudState::Local` comme les autres analyses |
| Spotlight bloqué quand la réponse dépasse le tuyau | moyenne | **connu** : lire la sortie dans un fil |
| Lecture qui change la date d'accès (fausse les dossiers oubliés) | moyenne | **connu** : remettre `atime` après lecture |
| Durée d'une question Claude non bornée | moyenne | **connu** : plafonner les appels d'outils par question |
| Liste des dossiers principaux incomplète sous Linux (`Public`, `Templates`) | moyenne | **connu** : macOS protégé par son ACL ; à construire depuis l'OS |
| Historique après « archiver » puis « annuler », abandon de restauration compté comme annulé | moyenne | **connu** : affichage seulement, aucun fichier en jeu |
| Portée « dossiers habituels » : dossier illisible annoncé comme parcouru | moyenne | **connu** |
| Doublons : échéance ignorée à l'intérieur d'un groupe de gros fichiers | basse | **connu** |

Aucune des trois relectures n'a trouvé de chemin de **perte définitive** de fichier : tout passe par la corbeille et chaque action est rejugée au moment de l'exécution.

### 4.8 Espace Photographe (plan, rien n'est encore codé)

Ce que le mot de passe de l'espace **protège** : quelqu'un qui ouvre Organizer sur ta
session et veut parcourir l'espace, et quelqu'un qui lit les fichiers que l'espace crée
(miniatures, aperçus, scores, séances), même copiés dans une sauvegarde Time Machine.

Ce qu'il **ne protège pas** (dit dans les règles, n° 5, et dans l'écran du mot de passe) :
- tes photos et vidéos originales, des fichiers normaux que le Finder ouvre ;
- les fichiers XMP à côté des RAW ;
- les chemins des fichiers dans le journal ;
- un programme malveillant qui tourne sous ta session pendant que l'espace est
  déverrouillé (il peut lire l'écran ou la mémoire) ;
- un attaquant root.

La vraie protection de tes photos, c'est une session macOS à ton nom avec un mot de passe,
et FileVault.

| # | Menace | Parade prévue | Vérification prévue |
|---|---|---|---|
| P1 | Miniatures ou aperçus lisibles en clair sur le disque | coffre chiffré XChaCha20-Poly1305 ; noms de fichiers du cache = HMAC du chemin ; miniatures servies à l'interface sans cache disque | scénario « Les caches sont chiffrés » : aucun JPEG reconnaissable dans le dossier de l'espace |
| P2 | Mot de passe ou clé retrouvé sur le disque | seuls le sel, les paramètres argon2id et la clé de données **chiffrée** sont écrits ; clé en mémoire seulement, effacée au verrouillage (`zeroize`) | test : aucune clé ni mot de passe dans les fichiers de l'espace |
| P3 | Essais de mots de passe | en direct : délai progressif ; sur une copie du fichier : argon2id réglé à environ 0,5 s par essai (mesuré) et 12 caractères minimum. Le compteur d'échecs est en clair, donc contournable par une copie : on ne compte que sur argon2id | test : délai appliqué ; paramètres mesurés notés |
| P4 | Une photo, miniature ou vidéo part vers une IA cloud | aucun module `photo` ne peut appeler `claude` ni le réseau (test d'architecture) ; l'assistant ne reçoit jamais de pixels | scénario « Aucune photo vers le cloud » |
| P5 | Les noms des photos rejetées se lisent dans le journal | assumé (reprise après plantage) et dit à l'utilisateur ; question P-Q6 du plan | relecture |
| P6 | L'import abîme la carte | la carte est ouverte en lecture seule ; aucune écriture, aucun déplacement, aucune suppression ; « formater » n'existe pas | scénario « Import vérifié » : empreintes de la carte identiques avant et après |
| P7 | Copie corrompue comptée comme importée | empreinte BLAKE3 de la source comparée à celle de la destination relue ; fichier partiel sous un nom temporaire, jamais compté | test : copie tronquée refusée |
| P8 | Un RAW modifié par l'écriture des notes | notes dans un `.xmp` à côté ; le RAW n'est jamais ouvert en écriture | scénario « Les RAW ne sont jamais modifiés » (empreinte inchangée) |
| P9 | Rejet automatique d'une bonne photo | aucune suggestion n'agit seule ; « accepter les suggestions » = aperçu + un lot annulable | scénarios « Jamais de rejet automatique » et « lot annulable » |
| P10 | Touch ID donne une fausse impression de sécurité | sans signature Apple, pas de clé liée à la biométrie (plan P-Q1) : Touch ID désactivé ou présenté comme un confort | décision P-Q1 |
| P12 | Lecture d'un RAW piégé (fichier malformé sur une carte) | la lecture passe par ImageIO, le décodeur du système (mis à jour avec macOS) ; nos appels `unsafe` sont confinés dans `crates/media/src/imageio.rs`, chaque bloc justifié (`undocumented_unsafe_blocks = deny`), le reste du dépôt garde `unsafe_code = forbid` | tests sur images générées ; fichier non-image refusé proprement |
| P13 | Écrire un XMP écrase les réglages de Lightroom | mise à jour champ par champ (`xmp:Rating`, `xmp:Label`), le reste gardé ; exception à F1 limitée aux `.xmp` ; ancien contenu au journal avant l'écriture ; fichier changé depuis l'aperçu laissé tel quel ; annulation (XMP créés à la corbeille) | tests : réglages `crs:*` gardés, RAW à empreinte inchangée, annulation, `.ARW` refusé |
| P11 | Bibliothèque RAW sous licence incompatible | outils du système sur macOS ; LGPL exclue tant que P-Q2 n'est pas tranchée | PLAN §10.2 |

## 5. Hors périmètre (assumé)

- Un attaquant déjà root sur la machine.
- La sécurité d'Ollama lui-même et des serveurs d'Anthropic.
- Le vol physique de la machine (FileVault / BitLocker / LUKS relèvent de l'OS).
