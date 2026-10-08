Feature: Organisation des fichiers

  Scenario: Rien ne bouge sans validation
    Given un dossier temporaire contenant 20 fichiers en vrac
    When je lance une analyse
    Then un aperçu de rangement est proposé
    And les 20 fichiers sont toujours à leur emplacement d'origine

  Scenario: Annuler un rangement
    Given j'ai appliqué un rangement qui a déplacé 20 fichiers
    When je clique sur "Annuler le dernier rangement"
    Then les 20 fichiers sont revenus à leur emplacement d'origine

  Scenario: Pas d'écrasement en cas de conflit
    Given le dossier de destination contient déjà "facture.pdf"
    When un autre "facture.pdf" y est rangé
    Then les deux fichiers existent
    And le second s'appelle "facture (2).pdf"

  Scenario: Dossiers interdits
    Given un dossier temporaire contenant un dépôt git et un dossier node_modules
    When je lance une analyse
    Then aucun de leurs fichiers n'est proposé au rangement

  Scenario: RAW et JPEG restent ensemble
    Given les fichiers "DSC0001.ARW" et "DSC0001.JPG" pris au même moment
    When ils sont rangés
    Then ils arrivent dans le même dossier
