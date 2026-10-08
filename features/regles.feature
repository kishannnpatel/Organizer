Feature: Règles automatiques

  Scenario: Simulation avant activation
    Given une règle "PDF contenant facture → Factures/année"
    When je la teste en simulation
    Then je vois la liste des fichiers concernés
    And aucun fichier n'a été déplacé

  Scenario: Pas de corbeille silencieuse
    Given une règle dont l'action est "proposer la corbeille"
    When elle se déclenche
    Then une confirmation m'est demandée avant toute mise à la corbeille
