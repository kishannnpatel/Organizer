Tu vas construire une application de bureau multiplateforme (macOS, Linux, Windows)
qui :
1) organise les fichiers de l'utilisateur avec l'aide d'une IA,
2) propose de ranger chaque nouveau fichier (téléchargements, captures…),
3) détecte les dossiers oubliés depuis longtemps (ranger, archiver, corbeille),
4) analyse l'espace disque et permet une recherche en langage naturel,
5) surveille les températures et l'état de la machine,
6) permet de contrôler les ventilateurs quand le matériel et le système le permettent,
7) repose sur un moteur de décision vérifiable : cascade règles → embeddings → LLM,
   explications, autonomie progressive, politiques non contournables, banc
   d'évaluation, CLI et serveur MCP (docs/SPEC.md §3.13 à §3.23).

Lis CLAUDE.md, docs/SPEC.md et tous les fichiers de features/.

PHASE 0 — PLAN UNIQUEMENT. N'écris aucun code.

Produis docs/PLAN.md contenant :
1. L'architecture : cœur commun en Rust, adaptateurs par OS (fichiers, métadonnées,
   corbeille, capteurs, ventilateurs), interface web, helper privilégié séparé.
   Indique ce qui tourne avec quels droits, sur chaque OS.
2. Un tableau de compatibilité par OS pour CHAQUE fonctionnalité :
   supporté / partiel / impossible, avec la raison et la source.
   En particulier : date de dernière ouverture d'un fichier, lecture des
   températures, contrôle des ventilateurs (Intel Mac, Apple Silicon, Linux,
   Windows, portables vs fixes).
3. Pour les capteurs et ventilateurs : les API, clés SMC, interfaces hwmon ou
   bibliothèques exactes, avec leur SOURCE. N'invente rien : si tu n'es pas sûr,
   écris "à vérifier sur matériel réel".
4. La stratégie de classement : règles locales d'abord, IA seulement pour les cas
   ambigus. Quelles données partent vers l'IA, dans quel cas.
5. Les incréments, ordonnés, chacun avec le test qui le valide. Ordre imposé :
   cœur fichiers (aperçu, journal, annulation, corbeille) → politiques →
   jeu de données de démo + banc d'évaluation → moteur de décision en cascade
   + explications → surveillance → apprentissage des corrections → autonomie
   progressive → dossiers oubliés → documents sensibles → espace disque →
   recherche → CLI → serveur MCP → packs de règles → températures →
   ventilateurs EN DERNIER.
   macOS d'abord, puis Linux, puis Windows.
6. Chaque dépendance (crate Rust, paquet npm) avec la preuve qu'elle existe,
   sa licence et sa maintenance.
7. Le modèle de menaces (docs/THREATS.md), surtout le helper privilégié,
   l'injection de prompt via les noms et contenus de fichiers, et le serveur MCP.
8. La direction de design via le skill anti-slop-design (contexte, genre, thème)
   avant tout code d'interface.
9. Les risques et questions ouvertes.

Puis ARRÊTE-TOI et attends ma validation.

Pour chaque incrément : utilise la commande /increment.
