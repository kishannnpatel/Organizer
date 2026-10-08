Feature: Surveillance des nouveaux fichiers

  Scenario: Proposition de rangement
    When un fichier "facture-octobre.pdf" arrive dans Téléchargements
    Then une notification propose une destination pour ce fichier

  Scenario: Téléchargement en cours ignoré
    When un fichier "video.mp4.crdownload" apparaît
    Then aucune notification n'est envoyée tant qu'il n'est pas terminé

  Scenario: Fichiers en rafale
    When 12 fichiers arrivent en moins d'une minute
    Then une seule notification regroupe les 12 fichiers
