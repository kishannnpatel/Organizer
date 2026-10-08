Feature: Documents sensibles

  Scenario: Un RIB qui traîne sur le Bureau
    Given un fichier sur le Bureau contenant un IBAN valide
    When l'analyse est lancée
    Then l'app propose de le déplacer dans le dossier protégé

  Scenario: Faux positif évité
    Given un fichier contenant une suite de 16 chiffres qui échoue au contrôle de Luhn
    Then il n'est pas signalé comme carte bancaire

  Scenario: Jamais vers une IA cloud
    Given l'IA cloud et la lecture du contenu sont activées
    And un document détecté comme sensible
    When il est classé
    Then son contenu n'est pas envoyé à l'IA cloud
