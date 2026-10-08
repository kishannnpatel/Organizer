Feature: Autonomie progressive

  Scenario: Promotion proposée, pas imposée
    Given j'ai accepté 20 propositions "captures d'écran" sans correction
    Then l'app me propose de passer ce type au niveau 1
    And le niveau ne change que si j'accepte

  Scenario: Une correction fait redescendre
    Given le type "factures" est au niveau 2
    When je corrige une proposition de ce type
    Then le type "factures" passe au niveau 1

  Scenario: La corbeille reste toujours au niveau 0
    When je tente de passer "mettre à la corbeille" au niveau 1
    Then c'est refusé avec une explication
