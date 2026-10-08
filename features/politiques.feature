Feature: Politiques non contournables

  Scenario: L'IA propose la corbeille sur un fichier récent
    Given un fichier modifié il y a 3 jours
    When l'IA propose de le mettre à la corbeille
    Then la politique refuse
    And la raison est visible dans "Pourquoi ?"

  Scenario: La CLI respecte les politiques
    Given un plan JSON modifié à la main pour déplacer un fichier d'un dépôt git
    When je lance "organizer apply" sur ce plan
    Then l'action sur ce fichier est refusée

  Scenario: Un pack ne peut pas retirer une politique de sécurité
    When j'importe un pack qui désactive la protection des photos personnelles
    Then l'import est refusé
