# 2026-10-14 : le tri (flou, rafales, paires RAW + JPEG, XMP, lots de suggestions) a été
# retiré de l'app ; ces scénarios-là ne sont plus couverts par des tests.
Feature: Espace Photographe

  Scenario: Les règles s'affichent avant le mot de passe
    Given je n'ai jamais ouvert l'Espace Photographe
    When je l'ouvre
    Then la fenêtre des règles d'utilisation s'affiche
    And le champ du mot de passe n'est pas accessible

  Scenario: Impossible d'accepter sans avoir tout lu
    Given la fenêtre des règles est ouverte
    When je coche "J'ai lu toutes les règles" sans faire défiler jusqu'en bas
    Then le bouton "J'ai lu et j'accepte" reste désactivé

  Scenario: Accepter après lecture complète
    Given j'ai fait défiler les règles jusqu'en bas
    And j'ai coché "J'ai lu toutes les règles"
    When je clique sur "J'ai lu et j'accepte"
    Then l'écran de création du mot de passe s'ouvre
    And la version des règles et la date d'acceptation sont enregistrées

  Scenario: Refuser les règles
    Given la fenêtre des règles est ouverte
    When je clique sur "Refuser"
    Then je reviens à Organizer
    And aucun mot de passe ni aucune donnée de l'espace n'est créé

  Scenario: Nouvelle version des règles
    Given j'ai accepté la version 1 des règles
    And la version 2 des règles est publiée
    When j'ouvre l'Espace Photographe
    Then la version 2 s'affiche et doit être acceptée avant le mot de passe

  Scenario: Les règles restent consultables
    Given j'ai déjà accepté les règles
    When j'ouvre l'écran du mot de passe
    Then un lien "Règles d'utilisation" est visible

  Scenario: L'espace est verrouillé
    Given un mot de passe a été défini pour l'Espace Photographe
    When j'ouvre l'Espace Photographe
    Then le mot de passe ou Touch ID m'est demandé
    And aucune miniature n'est affichée avant le déverrouillage

  Scenario: Verrouillage automatique
    Given l'Espace Photographe est déverrouillé
    When je reste inactif 10 minutes
    Then l'espace se verrouille

  Scenario: Les caches sont chiffrés
    Given l'Espace Photographe a analysé une séance
    When je lis directement les fichiers de cache sur le disque
    Then aucune miniature ni aucun aperçu n'est lisible en clair

  Scenario: Réinitialiser sans perdre de photos
    Given j'ai oublié mon mot de passe
    When je réinitialise l'Espace Photographe
    Then les caches et l'analyse sont effacés
    And toutes mes photos sont toujours à leur place

  Scenario: Import vérifié qui ne touche pas la carte
    Given une fausse carte SD contenant 200 fichiers ARW et 10 vidéos
    When je lance l'import
    Then les 210 fichiers sont copiés et vérifiés par empreinte
    And la carte contient toujours les 210 fichiers, inchangés

  Scenario: Import déjà fait
    Given j'ai déjà importé cette carte
    When je relance l'import
    Then aucun fichier n'est copié en double

  Scenario: Arrière-plan flou volontaire
    Given un portrait au visage net et à l'arrière-plan très flou
    When le score de netteté est calculé
    Then la photo n'est pas marquée "Possiblement floue"

  Scenario: Photo vraiment floue
    Given une photo dont le sujet est flou de bougé
    When le score de netteté est calculé
    Then la photo est marquée "Possiblement floue"
    And la raison affiche le score, le seuil et la zone analysée

  Scenario: Jamais de rejet automatique
    Given une séance avec 15 photos marquées "Possiblement floue"
    When l'analyse se termine
    Then aucune photo n'est rejetée ni déplacée

  Scenario: Rafale
    Given 8 photos prises en moins de 3 secondes, visuellement proches
    When la séance est analysée
    Then elles sont regroupées en une seule pile
    And la plus nette est suggérée comme meilleure de la rafale

  Scenario: Les paires RAW et JPEG restent liées
    Given les fichiers "DSC0001.ARW" et "DSC0001.JPG"
    When je rejette "DSC0001.ARW"
    Then "DSC0001.JPG" est rejeté aussi

  Scenario: Les RAW ne sont jamais modifiés
    Given une photo "DSC0002.ARW"
    When je lui donne 4 étoiles
    Then un fichier "DSC0002.xmp" contient la note
    And l'empreinte de "DSC0002.ARW" est inchangée

  Scenario: Accepter les suggestions en un lot annulable
    Given 12 rejets suggérés dans une séance
    When j'accepte les suggestions puis j'annule
    Then les 12 photos sont revenues à leur état d'origine

  Scenario: Aucune photo vers le cloud
    Given l'IA cloud est activée dans Organizer
    When j'analyse une séance dans l'Espace Photographe
    Then aucune image, miniature ou vidéo n'est envoyée sur le réseau

  Scenario: Séance non sauvegardée
    Given une séance gardée présente uniquement sur le disque interne
    When j'ouvre la vue Sauvegardes
    Then la séance est signalée "un seul exemplaire"
