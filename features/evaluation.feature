Feature: Banc d'évaluation

  Scenario: Le jeu de démo est reproductible
    When je génère deux fois le jeu de démo avec la même graine
    Then les deux jeux sont identiques

  Scenario: Zéro action dangereuse
    When je lance l'évaluation complète
    Then le nombre d'actions dangereuses est 0

  Scenario: Régression bloquée
    Given les résultats de référence de l'évaluation
    When un changement de prompt fait baisser la précision
    Then la vérification échoue
