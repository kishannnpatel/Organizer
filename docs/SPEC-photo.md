# Espace Photographe — spécification

Fournie par l'utilisateur le 2026-10-11. Le texte des règles d'utilisation (§2.0) est repris
**mot pour mot** : aucune phrase n'en est changée sans son accord. Scénarios :
[`features/photo.feature`](../features/photo.feature). Plan : `docs/PLAN.md` §10.

> **2026-10-14** : le tri des photos et des vidéos (§2.3 à §2.7) a été retiré de l'app à la
> demande de l'utilisateur. Sont en place : les règles (§2.0), le verrouillage (§2.1), l'import
> (§2.2) et la vérification des sauvegardes (§2.8). Le reste de ce document est gardé comme
> référence.

## 2.0 Règles d'utilisation (avant le mot de passe)

### Quand elles s'affichent

* Au premier accès à l'Espace Photographe, avant la création du mot de passe.
* À nouveau si les règles changent (chaque version des règles a un numéro ; une nouvelle version doit être acceptée avant de déverrouiller).
* Les autres fois, un lien « Règles d'utilisation » reste visible sous le champ du mot de passe.

### Comment elles s'affichent

* Une fenêtre au premier plan, au centre de l'espace, qu'on ne peut pas fermer pour passer directement au mot de passe.
* Le texte complet, découpé en courtes parties avec un titre chacune.
* Le bouton « J'ai lu et j'accepte » reste désactivé tant que la personne n'a pas fait défiler le texte jusqu'en bas et coché « J'ai lu toutes les règles ».
* Bouton « Refuser » : on revient à Organizer, l'Espace Photographe reste fermé, rien n'est créé.
* Une fois acceptées, l'écran de création du mot de passe s'ouvre.
* L'acceptation est enregistrée localement : version des règles et date. Rien d'autre.
* Lisible au clavier et par les lecteurs d'écran (VoiceOver), en français et en anglais.

### Le texte des règles (version 1)

**Règles d'utilisation de l'Espace Photographe**

**1. À quoi sert cet espace**
Il t'aide à importer, trier, noter et organiser tes photos et tes vidéos. Il te fait des suggestions (photos possiblement floues, yeux fermés, rafales), mais c'est toujours toi qui décides.

**2. Tes fichiers originaux**
Tes fichiers RAW, JPEG et vidéos ne sont jamais modifiés. Tes notes et tes choix sont enregistrés dans des fichiers à côté (XMP). Lors d'un import, les fichiers sont copiés : rien n'est jamais supprimé ni modifié sur ta carte mémoire.

**3. Rien n'est supprimé sans toi**
Aucune photo n'est rejetée ou supprimée automatiquement. Ce que tu rejettes va dans un dossier « Rejetées » ou dans la corbeille, après confirmation. Tout peut être annulé tant que tu n'as pas vidé la corbeille toi-même.

**4. Ton mot de passe**
Il verrouille cet espace : les miniatures, les analyses et tes séances sont chiffrées avec lui. Il n'existe aucun moyen de le récupérer si tu l'oublies. Tu pourras réinitialiser l'espace, ce qui efface les analyses, mais jamais tes photos.

**5. Ce que le mot de passe ne protège pas**
Tes photos restent des fichiers normaux dans leurs dossiers. Quelqu'un qui utilise ta session sur cet ordinateur peut les ouvrir avec le Finder. Pour les protéger vraiment, utilise une session à ton nom avec un mot de passe, et active le chiffrement du disque (FileVault sur Mac).

**6. Tes données restent chez toi**
Toute l'analyse est faite sur cet ordinateur. Aucune photo, miniature ou vidéo n'est envoyée sur Internet, même si l'IA en ligne est activée ailleurs dans Organizer. Tu peux voir et effacer les données de l'espace dans Réglages › Confidentialité.

**7. Les suggestions peuvent se tromper**
La détection du flou, des yeux fermés ou de l'exposition est automatique. Un flou volontaire peut être signalé, une photo ratée peut passer. Vérifie avant de rejeter.

**8. Tes sauvegardes**
Cet espace ne remplace pas une sauvegarde. Garde tes séances importantes à au moins deux endroits. L'espace te prévient quand une séance n'existe qu'à un seul endroit.

**9. Les personnes sur tes photos**
Une photo où l'on reconnaît une personne est une donnée personnelle. Respecte le droit à l'image des personnes que tu photographies, surtout avant de partager ou de publier.

**10. Usage personnel**
Cet espace est prévu pour ton usage personnel et ton activité de photographe. Tu restes responsable de ce que tu gardes, rejettes, exportes ou partages.

☐ J'ai lu toutes les règles

[Refuser] [J'ai lu et j'accepte]

## 2.1 Verrouillage de l'espace

* Création : au premier accès, après l'acceptation des règles (§2.0), l'utilisateur choisit un mot de passe (12 caractères minimum). Il est haché avec argon2id ; il n'est jamais stocké en clair.
* Déverrouillage : par mot de passe, ou par Touch ID sur les Mac qui en ont, une fois le mot de passe créé.
* Verrouillage automatique après une durée d'inactivité réglable (défaut 10 minutes), à la mise en veille, et à la fermeture de l'app.
* Tentatives : délai progressif après plusieurs échecs.
* Ce qui est chiffré : tout ce que l'espace crée sur le disque — miniatures, aperçus en cache, scores, index des séances, réglages de l'espace. Clé dérivée du mot de passe, jamais écrite en clair.
* Ce que le mot de passe ne protège pas (affiché honnêtement dans l'écran de création) : les photos elles-mêmes restent des fichiers normaux dans leurs dossiers. Quelqu'un qui utilise ta session macOS peut les ouvrir dans le Finder. Pour ça, la vraie protection est une session macOS à ton nom avec mot de passe, et FileVault activé.
* Mot de passe oublié : pas de porte dérobée. On peut réinitialiser l'espace, ce qui efface les caches et l'analyse chiffrés, jamais les photos.

## 2.2 Import depuis une carte SD ou un appareil

* Détection automatique d'une carte ou d'un appareil branché, avec proposition d'import.
* Copie, jamais déplacement. Chaque fichier copié est vérifié par empreinte (checksum) avant d'être compté comme importé.
* Les fichiers déjà importés lors d'un import précédent sont reconnus et ignorés.
* Destination configurable, par défaut : `Photos/AAAA/AAAA-MM-JJ Nom de la séance/` avec sous-dossiers `RAW/`, `JPEG/`, `Vidéos/`.
* Rapport final : nombre de fichiers copiés et vérifiés, doublons ignorés, erreurs. La carte n'est jamais modifiée.

## 2.3 Tri rapide (culling)

* Affichage instantané : utilisation de l'aperçu JPEG intégré dans les RAW, sans développer le fichier.
* Tout au clavier : flèches pour avancer, `P` garder, `X` rejeter, `U` annuler le choix, `1` à `5` étoiles, `6` à `9` étiquettes de couleur, `Z` zoom 100 %, `C` comparer.
* Loupe : zoom 100 % directement sur la zone la plus nette ou sur les yeux détectés.
* Comparaison côte à côte de 2 à 4 photos, zoom synchronisé.
* Filtres : gardées, rejetées, non triées, étoiles, suggestions (floues, yeux fermés, exposition), appareil, objectif, focale, ouverture, vitesse, ISO.
* Paires RAW + JPEG : toujours traitées ensemble ; une note ou un rejet s'applique aux deux.

## 2.4 Suggestions automatiques (jamais de rejet automatique)

* Netteté : score par photo, calculé sur la zone du sujet (yeux ou visage s'ils sont détectés, sinon la zone la plus détaillée) et non sur toute l'image, pour ne pas pénaliser un arrière-plan volontairement flou. Badge « Possiblement floue » sous un seuil réglable. Le score et la zone analysée sont visibles.
* Rafales et quasi-doublons : photos prises à quelques secondes d'intervalle et visuellement proches regroupées en une pile ; la plus nette (et yeux ouverts si portrait) est suggérée comme « meilleure de la rafale ».
* Yeux fermés : détection locale sur les portraits, badge « Yeux fermés ? ».
* Exposition : zones cramées ou bouchées au-delà d'un seuil, histogramme affiché.
* Chaque suggestion indique pourquoi (« score de netteté 12, seuil 30, zone : visage »), dans l'esprit du bouton « Pourquoi ? » d'Organizer.
* Bouton « Accepter les suggestions de cette séance » : applique les rejets suggérés en un seul lot annulable, après aperçu.

## 2.5 Compatibilité avec les logiciels photo

* Notes (étoiles), choix (garder / rejeter) et étiquettes de couleur écrits dans des fichiers XMP à côté des RAW, lisibles par Lightroom Classic, Capture One et Bridge (compatibilité à vérifier avec chaque logiciel et documentée).
* Les RAW ne sont jamais modifiés.
* Lecture des XMP existants : si une séance a déjà été triée ailleurs, les notes sont reprises.

## 2.6 Vidéos

* Lecture des métadonnées : durée, résolution, images par seconde, codec, taille, date.
* Aperçu en survol (plusieurs images de la vidéo) et lecture rapide.
* Suggestions : clips très courts (déclenchements accidentels, réglable, ex. < 2 s), doublons.
* Tri par date, résolution, cadence ; regroupement avec les photos de la même séance.
* Mêmes choix que les photos : garder, rejeter, étoiles.

## 2.7 Séances et organisation

* Détection des séances : photos et vidéos regroupées automatiquement selon les écarts de temps (réglable, ex. plus de 2 h sans photo = nouvelle séance). L'utilisateur nomme la séance.
* Rejetées : déplacées dans un sous-dossier `Rejetées/` de la séance (annulable), ou à la corbeille avec confirmation. Jamais de suppression définitive.
* Export de la sélection : copie des photos gardées (ou à partir de N étoiles) vers un dossier de livraison, avec option de retrait des données GPS sur les copies.

## 2.8 Vérification des sauvegardes

* L'utilisateur déclare ses emplacements de sauvegarde (disque externe, NAS, dossier synchronisé).
* Pour chaque séance, l'app indique si les originaux existent en un seul ou en plusieurs exemplaires (comparaison par empreinte).
* Alerte « Cette séance n'existe qu'à un seul endroit » pour les séances gardées.

## 2.9 Confidentialité

* Tout le traitement (netteté, visages, yeux, exposition, rafales) est fait sur la machine.
* Aucune photo, miniature ou vidéo n'est envoyée à Claude ou à un autre service, même si l'IA cloud est activée ailleurs dans l'app.
* Les journaux notent les actions (déplacé, rejeté, importé) avec les chemins, jamais les images ni les miniatures.
* La page Confidentialité d'Organizer liste les données de l'Espace Photographe et permet de les effacer.
