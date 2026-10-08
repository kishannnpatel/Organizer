Feature: Rapport et historique

  Scenario: Le rapport dit où est chaque fichier après un rangement
    When j'applique un rangement
    Then je vois, dossier par dossier, chaque fichier et son ancien nom
    And les applications laissées en place, avec leur chemin complet

  Scenario: Même plus tard, je sais où sont mes fichiers
    Given un fichier rangé, puis remis en place par une annulation, puis rangé à nouveau
    Then l'historique donne sa place actuelle et son emplacement d'origine
