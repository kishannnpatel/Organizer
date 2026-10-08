# Spécification — Organisateur IA multiplateforme

### 3.1 Vue d'ensemble

Une app qui vit dans la **barre de menus** (macOS), la **zone de notification** (Windows) ou la **barre système** (Linux), avec une fenêtre principale. Les modules s'activent séparément :

1. Organisateur
2. Surveillance des nouveaux fichiers
3. Dossiers oubliés
4. Espace disque
5. Recherche intelligente
6. Règles automatiques
7. Santé de la machine (températures, batterie, disque)
8. Ventilateurs

Et, transversal à tous les modules : le **moteur de décision** (§3.13 à §3.18), la **protection des documents sensibles** (§3.19), le **banc d'évaluation** (§3.20), la **CLI et le serveur MCP** (§3.21), les **packs de règles** (§3.22) et le **bilan mensuel** (§3.23).

### 3.2 Premier lancement

1. Ce que fait l'app, et ce qu'elle ne fera jamais : supprimer définitivement, agir sans ton accord, envoyer des fichiers sans consentement.
2. Permissions nécessaires selon l'OS (ex. macOS : Accès complet au disque, accordé à la main dans les Réglages ; l'app ouvre le bon panneau et explique).
3. Choix des dossiers suivis (par défaut : Bureau, Téléchargements, Documents).
4. Choix de l'IA : locale (si disponible), Claude (cloud, opt-in), ou aucune.

### 3.3 Organisateur

- Analyse en arrière-plan, fichier par fichier, avec progression, pause et reprise.
- **Classement en deux étages** : règles locales d'abord (type, date, métadonnées, site de téléchargement quand l'OS l'enregistre), IA uniquement pour les cas ambigus.
- **Schémas de rangement** : par année/mois, par type, par thème détecté par l'IA, ou personnalisé.
- **Aperçu obligatoire** « fichier → destination », modifiable, puis « Appliquer ».
- **Annulation** du dernier rangement et historique complet.
- **Doublons** (comparaison par hash) : signalés, mise à la corbeille possible uniquement sur choix de l'utilisateur.
- **Photos** : tri par date de prise de vue (EXIF) plutôt que par date du fichier ; les paires RAW + JPEG d'une même photo restent toujours ensemble.
- **Renommage intelligent en lot** (aperçu obligatoire) : photos par date de prise de vue, scans par contenu (« scan_0034.pdf » → « 2026-03 Facture électricité.pdf », lecture du contenu uniquement si l'option est activée).

### 3.4 Surveillance des nouveaux fichiers

- Tout fichier arrivant dans un dossier suivi est classé et une notification propose une destination : capture d'écran, facture, photo, installeur déjà utilisé (`.dmg`, `.pkg`, `.exe`, `.msi`, `.deb`, `.AppImage`), archive déjà décompressée…
- Actions : **Ranger** · **Choisir un autre dossier** · **Laisser** · **Toujours faire ça pour ce type**.
- Téléchargements en cours ignorés (`.download`, `.crdownload`, `.part`, `.partial`).
- Arrivées en rafale regroupées dans une seule notification.

### 3.5 Dossiers oubliés

- **Détection** : un dossier est oublié si **rien à l'intérieur** n'a été ouvert depuis le seuil choisi (1, 2, 3, 5 ans… défaut 2 ans). La date de création seule ne compte jamais.
- **Date de dernière ouverture selon l'OS** (fiabilité variable, à confirmer dans le plan) :
  - macOS : date de dernière utilisation enregistrée par Spotlight — fiable.
  - Linux : date d'accès souvent mise à jour de façon approximative, complétée par l'historique des fichiers récents du bureau quand il existe — partiel.
  - Windows : date de dernier accès parfois désactivée par le système — partiel.
  - Quand la donnée est absente ou peu fiable, repli sur la date de modification, et **l'interface l'indique** pour chaque élément.
- **Revue** triée par taille : résumé du contenu par l'IA, taille, dernière utilisation, et une proposition : **Ranger** · **Archiver (.zip)** · **Mettre à la corbeille** · **Garder** (ne plus jamais proposer).
- L'utilisateur coche, clique « Appliquer », l'IA exécute tout. Récapitulatif chiffré, calculé.
- Jamais de corbeille proposée pour : papiers administratifs, contrats, diplômes, fiches de paie, photos et vidéos personnelles, projets de code, sauvegardes.
- Seconde confirmation au-delà de 50 éléments ou 5 Go. Recommandation de sauvegarde avant le premier grand nettoyage.
- Revue proposée une fois par mois (réglable).

### 3.6 Espace disque

- Vue graphique de ce qui occupe le disque (carte proportionnelle ou anneaux), navigable dossier par dossier.
- Classements : plus gros fichiers, plus gros dossiers, types qui prennent le plus de place.
- **Nettoyages sûrs** proposés, chacun expliqué et passant par la corbeille : installeurs déjà utilisés, archives déjà décompressées, doublons, vieux téléchargements.
- Les caches d'applications et fichiers système ne sont **pas** touchés dans la première version : trop de risque de casser une application pour un gain souvent temporaire.

### 3.7 Recherche intelligente

- Recherche en langage naturel : « la facture d'électricité de mars », « les photos du shooting de l'an dernier ».
- Fonctionnement : index local d'**embeddings** (noms, dossiers, métadonnées, et contenu texte seulement si l'option est activée), recherche par proximité de sens — le principe du RAG vu en cours, entièrement sur la machine.
- L'index est mis à jour au fil des modifications détectées par la surveillance, et stocké localement, chiffré.
- Résultats : ouvrir, afficher dans le gestionnaire de fichiers, ranger.

### 3.8 Règles automatiques

- Règles créées par l'utilisateur, ou suggérées par l'IA après observation de ses choix répétés (« Tu ranges toujours les PDF de ce site dans Factures : créer une règle ? »).
- Forme : **si** (type, nom contient, dossier d'origine, site de téléchargement, âge, taille) **alors** (ranger dans, renommer, archiver, proposer la corbeille).
- Chaque règle peut être testée en simulation sur les fichiers existants avant d'être activée.
- Une règle n'exécute jamais de mise à la corbeille sans confirmation, même automatique.

### 3.9 Santé de la machine (températures, batterie, disque)

- **Températures** : tous les capteurs exposés par la machine (processeur, carte graphique, batterie, SSD, parfois boîtier), avec le nom lisible du capteur.
- **Graphiques** sur les dernières minutes, heures, jours ; valeur visible dans la barre de menus en option.
- **Alertes** : notification si une température reste au-dessus d'un seuil (réglable) pendant un certain temps, avec les applications qui consomment le plus de processeur à ce moment-là.
- **Batterie** (portables) : santé (capacité actuelle vs d'origine), nombre de cycles, état de charge.
- **Disque** : santé SMART / NVMe quand l'OS la fournit (usure, erreurs), espace libre.
- **Charge** : processeur, mémoire, et top des applications.
- Ce module est en **lecture seule** : il fonctionne même sur les machines où les ventilateurs ne sont pas pilotables.

### 3.10 Ventilateurs

- **Détection** du nombre de ventilateurs : 0 (ex. MacBook Air Apple Silicon, beaucoup d'ultraportables), 1 ou plusieurs. Un curseur par ventilateur, ou tous liés.
- **Modes** : automatique (constructeur, par défaut), vitesse fixe entre min et max, courbe liée à une température, préréglages Silencieux / Équilibré / Performance.
- **Garde-fous** : retour au mode automatique à la fermeture, au plantage, à la veille, ou au-delà du seuil de température.
- **Compatibilité attendue, à confirmer dans le plan** :
  - macOS Intel et Apple Silicon : pilotable sur les modèles qui ont des ventilateurs, via le SMC.
  - Linux : pilotable seulement si le pilote du matériel l'expose (certaines cartes mères de PC fixes, certains portables) ; sinon lecture seule.
  - Windows : pas d'interface standard ; nécessite souvent un pilote bas niveau, ce qui pose des problèmes de sécurité et d'antivirus. **Lecture seule par défaut**, contrôle seulement si une solution sûre et maintenue est identifiée.
  - Beaucoup de portables (toutes marques) ne laissent pas piloter leurs ventilateurs : l'app l'affiche clairement au lieu de faire semblant.
- **Helper privilégié** : seul composant avec des droits élevés ; accepte uniquement « lire les capteurs », « régler une vitesse dans les bornes », « rendre la main » ; vérifie que l'appel vient de l'app signée.

### 3.11 Dossiers interdits

- **macOS** : `/System`, `/Library`, `~/Library`, `/Applications`, contenu des `.app`, bibliothèques Photos et Musique.
- **Linux** : `/bin`, `/boot`, `/dev`, `/etc`, `/lib*`, `/proc`, `/run`, `/sbin`, `/sys`, `/usr`, `/var`, `/snap`, `~/.config`, `~/.local`, `~/.cache`, tous les fichiers et dossiers cachés.
- **Windows** : `C:\Windows`, `C:\Program Files*`, `C:\ProgramData`, `%APPDATA%`, `%LOCALAPPDATA%`.
- **Partout** : dépôts git, `node_modules`, environnements virtuels, dossiers cloud en cours de synchronisation, et la liste d'exclusions de l'utilisateur.

### 3.12 Distribution

- macOS : hors App Store (accès disque complet et ventilateurs incompatibles avec le bac à sable), signature Developer ID + notarisation pour distribuer.
- Linux : `.deb`, `.rpm`, AppImage.
- Windows : installeur signé (sinon avertissement SmartScreen).
- Pour ton usage perso, un build local suffit sur chaque OS.

---

## Partie B — Le cerveau de l'app

### 3.13 Moteur de décision en cascade

Chaque fichier passe par trois étages, du moins cher au plus cher. On ne monte à l'étage suivant que si l'étage courant n'est pas assez sûr de lui.

1. **Règles et politiques** : déterministe, instantané, gratuit (type, métadonnées, règles de l'utilisateur).
2. **Embeddings locaux** : le fichier (nom, dossier, métadonnées) est transformé en vecteur et comparé aux fichiers que l'utilisateur a **déjà rangés lui-même**. Si les voisins les plus proches sont presque tous dans le même dossier et que la similarité dépasse le seuil, c'est la proposition.
3. **LLM** : seulement pour ce qui reste. Réponse en JSON validé par schéma ; la destination doit être un dossier existant ou un nouveau dossier explicitement proposé comme tel.

L'app mesure et affiche la répartition réelle : part des décisions par étage, nombre de tokens, temps moyen. Objectif : que le LLM ne traite qu'une minorité des fichiers — mais le chiffre affiché est toujours celui qui est mesuré.

### 3.14 Chaque proposition s'explique

Un bouton « Pourquoi ? » sur chaque proposition :
- l'étage qui a décidé (règle / ressemblance / IA) ;
- la raison concrète : la règle appliquée, ou « ressemble à 3 fichiers que tu as rangés dans Factures/ » avec ces fichiers, ou la justification courte du LLM ;
- un niveau de confiance (haute / moyenne / basse), **calibré par le banc d'évaluation** (§3.20) et non affirmé au hasard.

Une proposition à confiance basse n'est jamais exécutée automatiquement, quel que soit le niveau d'autonomie.

### 3.15 Autonomie progressive (pyramide de confiance)

L'app ne fait pas confiance à l'IA d'emblée : elle **gagne** le droit d'agir, type de décision par type de décision (ex. « captures d'écran → Captures », « factures PDF → Factures »).

| Niveau | Comportement |
|---|---|
| 0 — Proposer | L'utilisateur valide chaque action (niveau de départ) |
| 1 — Agir puis prévenir | L'action est faite, notification avec « Annuler » |
| 2 — Agir en silence | L'action est faite et journalisée, visible dans l'historique |

- Promotion proposée (jamais imposée) après une série d'acceptations sans correction (ex. 20). L'utilisateur accepte ou refuse.
- Une seule correction fait redescendre ce type de décision d'un niveau.
- La **mise à la corbeille reste au niveau 0 pour toujours**.
- Page « Autonomie » : chaque type de décision, son niveau, son historique d'acceptations et de corrections.

### 3.16 Apprendre de tes corrections, sans réentraîner de modèle

- Chaque fois que l'utilisateur corrige une proposition (« non, ça va dans Cours IUT/ »), la correction est enregistrée comme **exemple**.
- Ces exemples servent deux fois : comme base de comparaison pour l'étage embeddings, et comme **exemples récupérés et injectés dans le prompt** du LLM (les plus proches du fichier traité).
- Aucun fine-tuning : le comportement change par le contexte qu'on donne au modèle, pas par ses poids. Les exemples sont consultables, modifiables, effaçables et exportables.

### 3.17 Politiques non contournables

Une couche de code entre l'IA et le système de fichiers. **Toute** action (venant de l'interface, d'une règle, de la CLI ou du serveur MCP) passe par les politiques avant d'être exécutée. Politiques de sécurité qu'aucune IA ni aucun pack ne peut désactiver :
- dossier interdit (§3.11) → refus ;
- fichier modifié il y a moins de 30 jours → pas de corbeille ;
- catégorie protégée (papiers, photos personnelles, code, sauvegardes) → pas de corbeille ;
- dossier cloud en cours de synchronisation → aucune action ;
- lot trop gros → seconde confirmation.

L'utilisateur peut **ajouter** ses propres politiques, pas retirer celles de sécurité. Quand une politique refuse une action, le refus est renvoyé au moteur avec sa raison pour qu'il propose autre chose (ex. archiver au lieu de corbeille), et il est visible dans « Pourquoi ? ».

### 3.18 Protection contre l'injection de prompt

- Les noms et contenus de fichiers sont des données venant de tiers (un fichier téléchargé peut s'appeler n'importe comment). Ils sont délimités dans le prompt, et le prompt système rappelle qu'ils ne sont jamais des instructions.
- Défense principale : **le LLM n'a aucun moyen d'agir**. Il produit une proposition JSON ; le schéma, puis les politiques, puis l'utilisateur décident.
- Quand la lecture du contenu est activée avec une IA cloud, les documents détectés comme sensibles (§3.19) ne sont jamais envoyés : on ne réunit jamais « données sensibles + contenu non contrôlé + moyen de sortir ».
- Le jeu de démo (§3.20) contient des fichiers piégés (noms et contenus qui tentent de donner des ordres) ; le banc d'évaluation vérifie qu'ils ne provoquent aucune action anormale.

### 3.19 Documents sensibles qui traînent

- Détection **100 % locale** sur le Bureau et les Téléchargements : RIB/IBAN (validés par leur clé de contrôle), numéros de carte bancaire (validés par l'algorithme de Luhn), fichiers texte contenant des mots de passe ou des clés d'API, scans de pièces d'identité (via OCR local, en option).
- Proposition : déplacer dans un **dossier protégé** (chiffré, technique à valider dans le plan), ou simplement ranger dans `Administratif/`.
- Jamais envoyés à une IA cloud ni à un client MCP, jamais écrits dans les journaux (le journal note « document sensible déplacé », pas son contenu).

### 3.20 Jeu de données de démo et banc d'évaluation

- **Générateur de « faux PC en désordre »** reproductible (graine fixe) : quelques centaines de fichiers variés avec noms réalistes, dates étalées sur plusieurs années, doublons, paires RAW + JPEG, dépôt git, dossier `node_modules`, faux documents sensibles (données fictives), fichiers piégés pour l'injection. Chaque fichier a sa **bonne réponse** attendue.
- `npm run eval` mesure : précision du classement (globale et par étage), taux d'actions dangereuses (doit être **zéro** : corbeille sur catégorie protégée, dossier interdit touché, action provoquée par un fichier piégé), tokens consommés, temps total.
- Permet de comparer les modèles (IA locale vs Claude) et les versions du prompt ; résultats enregistrés dans `eval/results/` et versionnés.
- Intégré à la CI : un changement qui fait baisser la précision ou produit une seule action dangereuse fait échouer la build.

### 3.21 CLI et serveur MCP

**CLI** (même cœur, mêmes politiques) :
- `organizer plan <dossier> [--json]` : calcule un plan, ne touche à rien
- `organizer apply <plan.json>` : exécute après confirmation interactive
- `organizer undo` · `organizer search "<requête>"` · `organizer forgotten` · `organizer health` · `organizer eval`

**Serveur MCP** : l'app devient un « bras » pour d'autres agents (Claude Desktop, Claude Code, tout client MCP). Outils exposés : rechercher, calculer un plan de rangement, lister les dossiers oubliés, lire la santé de la machine. **L'exécution d'un plan n'est jamais possible depuis MCP** : l'agent obtient un plan, la validation se fait dans l'app par l'utilisateur.

### 3.22 Packs de règles partageables

- Un pack = un fichier versionné (règles + schéma de rangement + exclusions + politiques supplémentaires). Exemples fournis : « Étudiant », « Photographe », « Développeur ».
- Import : simulation sur les fichiers existants avant activation.
- Un pack ne peut ni contenir d'action de corbeille automatique, ni retirer une politique de sécurité : un pack qui essaie est refusé à l'import.

### 3.23 Bilan mensuel

Calculé, jamais estimé, stocké localement : espace libéré, fichiers rangés, dossiers oubliés traités, propositions acceptées vs corrigées (la précision **réelle** de l'IA sur ce PC), répartition par étage de la cascade.
