# Organizer - toutes les fonctions en détail

Le [README](../README.md) donne l'essentiel ; ici, chaque page, l'IA, le ventilateur et les
garanties en détail.

## Ce que fait l'application

| Page | Ce qu'elle fait |
|---|---|
| Ranger | aperçu « avant → après » par type (factures, captures, photos, documents…), raison de chaque déplacement, décocher, corriger une destination, appliquer, annuler ; **rapport final** : où est chaque fichier, dossier par dossier, où sont restées les applications (jamais déplacées) et pourquoi le reste n'a pas bougé |
| Reprendre mon travail | les séances de travail des 3 à 30 derniers jours, retrouvées d'après les dates de modification des fichiers des dossiers habituels (une pause de plus de 45 minutes ouvre une nouvelle séance), jour par jour ; **« Tout rouvrir »** rouvre chaque document d'une séance dans son application (confirmation au-delà de 8 fichiers). Lecture seule |
| Demander à l'IA | une **bulle** en bas à droite, sur toutes les pages (⌘K), ouvre un panneau latéral de conversation : « où est ma facture EDF ? », « quel fichier contient « code wifi » ? », « où sont mes applications ? », « où est passé contrat.docx ? », « sur quel disque est mon projet 2023 ? » - cherche dans les noms, **dans le contenu** (texte, CSV, JSON, Word, Excel, PowerPoint, OpenDocument ; PDF et images via Spotlight), dans l'historique des rangements, dans les catalogues des disques externes ; bouton « Montrer » dans le Finder |
| Où sont mes fichiers | historique permanent : chaque fichier rangé, archivé, mis à la corbeille ou remis en place, avec sa place actuelle ; applications et éléments laissés en place à part |
| Constituer un dossier | les pièces d'une démarche retrouvées sur le Mac d'après le nom des fichiers (et, pour un RIB, un IBAN valide dans le contenu) : **dossier de location** (pièces qu'un bailleur peut demander, décret n° 2015-1437) ou **dossier sur mesure** (pièce d'identité, justificatif de domicile, RIB, avis d'imposition, bulletins de salaire, situation professionnelle, sécurité sociale) ; les plus récents cochés d'office, les pièces introuvables signalées ; **« Créer le dossier sur le Bureau »** y copie les documents choisis, numérotés et nommés d'après la pièce (« 01 - Pièce d'identité.pdf »). **Filigrane** proposé d'office (texte modifiable : la démarche, la date, à qui le dossier est destiné) : chaque PDF ou image devient un PDF dont chaque page porte le texte incrusté dans l'image, comme filigrane.beta.gouv.fr mais sans rien envoyer (PDFKit et AppKit du Mac) ; un document qui ne se filigrane pas n'est pas copié du tout. Les originaux ne bougent pas ; « Annuler » retire les copies |
| Mes papiers | carte d'identité, passeport, titre de séjour, permis de conduire retrouvés dans les dossiers habituels (images et PDF dont le nom l'annonce) ; la **date d'expiration est lue sur ce Mac** par la reconnaissance de texte d'Apple (Vision, sans réseau ; deux lectures à deux tailles) : bande MRZ en bas du document avec ses chiffres de contrôle, sinon la date à côté de « date d'expiration » / « valable jusqu'au » (plus tardive que la naissance et la délivrance), sinon la date la plus tardive, signalée « à vérifier » ; expirées en tête, en rouge, celles qui expirent dans moins de six mois signalées ; date corrigeable à la main ; **« Rappel dans Calendrier »** ouvre un évènement quatre mois avant l'expiration, que Calendrier propose d'ajouter ; le nombre de papiers à renouveler s'affiche à côté de « Mes papiers ». Seuls chemin, type et date sont gardés (`papiers.json`) ; un document déjà lu et inchangé n'est pas relu |
| Envoyer sans traces | avant d'envoyer des photos ou des documents choisis : ce qu'ils disent de toi sans qu'on le voie - **position GPS** où la photo a été prise (en rouge), appareil, date de prise de vue, numéro de série, XMP, IPTC, commentaires cachés ; auteur, « modifié en dernier par », société, modèle, propriétés personnalisées et photos géolocalisées d'un Word, Excel ou PowerPoint ; auteur, logiciel, dates et XMP d'un PDF - puis **« Créer les copies sans traces sur le Bureau »** : JPEG et PNG nettoyés sans recompression (orientation gardée), HEIC converti en JPEG puis nettoyé, documents Office réécrits sans propriétés (dates du paquet ramenées à 1980), PDF réécrit par PDFKit puis XMP effacé octet pour octet. Chaque copie est relue : s'il reste une trace, rien n'est copié. Les originaux ne bougent pas ; « Annuler » retire les copies |
| Nouveaux fichiers | surveille le dossier : chaque fichier arrivé est proposé (téléchargements en cours `.crdownload`, `.part`… ignorés) - rien ne bouge sans clic |
| Dossiers oubliés | dossiers dont rien n'a servi depuis 1, 3 ou 6 mois, ou 1 à 10 ans (date d'accès ou de modification, la source est affichée) → garder, archiver en `.zip` vérifié, ou corbeille |
| Dossiers vides | l'app cherche **toute seule**, dès l'ouverture de la page, dans tout le dossier personnel, les dossiers qui ont un nom mais rien dedans (ou seulement des sous-dossiers vides et le `.DS_Store` du Finder) → corbeille d'un clic, annulable ; jamais dans la Bibliothèque, un dépôt git, des dépendances ou un dossier caché |
| Doublons | taille, puis empreinte, puis comparaison octet par octet ; on garde le plus ancien, les copies vont à la corbeille après confirmation et seulement si les politiques l'acceptent ; une copie que les politiques garderont (photo, papier, code, fichier récent) est montrée d'emblée avec la raison, jamais cochée ; en dessous, les **versions d'un même fichier** (« devis.pdf », « devis (1).pdf », « devis - copie.pdf », même dossier, contenu différent) : on garde la plus récente, les anciennes ne partent que cochées à la main |
| Vieux téléchargements | ce qui traîne dans les Téléchargements sans avoir servi depuis 1, 3, 6 ou 12 mois, rangé par sorte : téléchargements inachevés, installeurs (.dmg, .pkg…), archives (.zip…) cochés d'office ; dossiers et autres fichiers à choisir soi-même → corbeille après confirmation, annulable |
| Documents sensibles | IBAN (clé mod 97), cartes (Luhn), clés et secrets → proposés dans « Documents sensibles/ » |
| Espace disque | dès l'ouverture, **ce qui prend de la place dans le dossier personnel**, dossier par dossier (mesuré, en parallèle), en **carte** (une case par élément, surface proportionnelle à la place mesurée) et en liste ; un clic descend dans un dossier, « Choisir un dossier… » mesure n'importe lequel ; détail par type et plus gros fichiers. La Bibliothèque et les photothèques sont listées mais jamais parcourues ; **« Données système »** : à la demande, les emplacements connus que macOS range sous ce nom sans les détailler (caches, sauvegardes d'iPhone, Xcode, Mail, Messages, corbeille, caches d'outils, instantanés Time Machine) sont mesurés en lecture seule, avec la façon de les réduire par les outils prévus ; ce que macOS protège est dit « accès refusé » |
| Recherche | locale, par mots et rapprochements de sens (énergie → électricité, EDF, facture → invoice…), ou **par site d'origine** (« caf », « impots.gouv.fr ») d'après l'adresse que macOS note à chaque téléchargement ; aussi depuis la bulle de l'IA (« le PDF téléchargé sur le site de la CAF ») ; aucune requête réseau |
| Ce que tu perdrais demain | les fichiers des dossiers habituels qui n'existent que sur ce Mac : hors des dossiers synchronisés avec iCloud (lu par Foundation) et modifiés depuis la dernière sauvegarde Time Machine (lue avec `tmutil` et les préférences de Time Machine, sans droits administrateur), ou tous s'il n'y a pas de sauvegarde ; dossier par dossier et les plus récents ; puis la liste « avant de vendre, donner ou faire réparer ce Mac ». Lecture seule |
| iCloud sur ce Mac | les fichiers d'iCloud Drive et des dossiers synchronisés (Bureau, Documents) restés dans le cloud par « Optimiser le stockage », qui ne s'ouvrent pas sans réseau : rien n'est coché d'office ; « Télécharger sur ce Mac » demande à iCloud de télécharger ceux qu'on a cochés (`NSFileManager`), comme le Finder. Rien n'est jamais retiré du Mac ni du cloud |
| Mes disques | les disques externes et clés USB branchés (lus avec `diskutil`, sans droits administrateur ; ni le disque du Mac, ni les installeurs `.dmg`) ; **« Cataloguer »** note le nom, la taille et la date de chaque fichier (jamais le contenu, rien n'est écrit sur le disque, une minute ou 200 000 fichiers au plus, paquets comptés pour un) ; ensuite **« Sur quel disque est… »** cherche dans les catalogues, disque branché ou non (« Montrer » s'il est branché), aussi depuis la bulle de l'IA ; « Oublier » retire un catalogue. Gardé dans `disques.json`, effacé par « Effacer mes données » |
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
cocher l'accord d'envoi. Claude reçoit alors la question et choisit lui-même ses outils -
tous **en lecture seule** : il ne peut ni déplacer, ni renommer, ni supprimer. Il ne reçoit
que des chemins, **jamais d'extrait de contenu** ; un document sensible (IBAN, carte, secret,
fiche de paie, y compris quand c'est le nom qui le trahit) n'est même pas nommé : seul leur
nombre est donné. La clé est rangée dans le Trousseau macOS ; `ANTHROPIC_API_KEY` marche aussi.

## Le ventilateur

Lire la vitesse ne demande aucun droit. Le mode manuel exige root (le firmware l'impose) :
au premier « Appliquer cette vitesse », macOS demande le mot de passe administrateur ; root
installe une copie du helper `organizer-fan` dans `/Library/PrivilegedHelperTools`, vérifie
son empreinte SHA-256 (inscrite dans l'app à la compilation) et seulement alors la lance
(`crates/fan-helper`, seul code `unsafe` du dépôt, confiné à `smc.rs`). Authentification dans
les deux sens par deux jetons à usage unique. Il n'accepte que `ping`, `set`, `auto` et `quit`, borne la consigne entre le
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
| Rien n'est perdu sur crash | reprise au démarrage ; testé en **tuant réellement** le processus en plein lot (déplacement, archivage, corbeille, copie) |
| Copies sûres | « Constituer un dossier » écrit des copies par création exclusive (jamais par-dessus un fichier), relues octet par octet ; une copie interrompue part à la corbeille à la reprise ; « Annuler » ne retire que les copies restées telles quelles |
| Zones intouchables | système, `~/Library`, applications, dépôts git, `node_modules`, environnements virtuels, paquets macOS, bibliothèques Photos/Musique, fichiers cachés |
| Politiques non contournables | l'exécuteur n'accepte qu'un `ApprovedBatch` que seule la revue des politiques sait construire (test `compile_fail`) ; pas de corbeille avant 30 jours (sauf un dossier vide, qui ne contient aucun travail) ni pour photos, papiers, code, sauvegardes |
| Course entre aperçu et exécution | identité (inode, taille, date) et contenu revérifiés au moment d'agir ; lien symbolique planté → refus |
| L'IA ne peut rien casser | ses outils ne font que chercher et lire ; un outil inventé est refusé ; 6 allers-retours au plus ; testé avec un faux Claude qui demande `supprimer_fichier` |
| Retrouver ses fichiers plus tard | la place actuelle de chaque fichier est recalculée à partir du journal (rangé → annulé → rangé à nouveau : testé) |

Les entrées absurdes (dossier absent, `/`, `/System`, chemin relatif, `..`, rien de coché,
annuler sans rien à annuler, deuxième instance) donnent un message clair, jamais un plantage.

## Captures

Preuves dans [captures/](captures) : l'app en marche (01 à 04, puis 09 à 17 : santé, doublons
refusés par une politique, documents sensibles, espace disque, nouveaux fichiers, dossiers
oubliés, recherche, règles, bilan ; 18 à 24 : ventilateur, rapport après rangement avec les
applications, l'IA qui trouve un fichier par son contenu, les applications, une facture
rangée, l'historique ; 25 et 26 : la nouvelle interface, contrôle du Mac et rangement ; 27 :
dossiers vides mis à la corbeille ; 28 : plein écran en anglais ; 29 : apparence claire et émeraude), le filet qui tourne (05), le hook qui refuse un commit dangereux (06),
l'historique par incrément (07), les failles trouvées par les agents relecteurs puis
corrigées (08).

