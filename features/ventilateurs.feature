Feature: Ventilateurs

  Scenario: Machine sans ventilateur
    Given une machine qui déclare 0 ventilateur
    When j'ouvre le module Ventilateurs
    Then je vois un message expliquant qu'il n'y a pas de ventilateur
    And un lien vers le module Santé

  Scenario: Ventilateurs non pilotables
    Given une machine dont les ventilateurs sont visibles mais pas pilotables
    When j'ouvre le module Ventilateurs
    Then je vois leur vitesse en lecture seule et la raison

  Scenario: Un curseur par ventilateur
    Given une machine qui déclare 2 ventilateurs pilotables
    Then je vois 2 curseurs de vitesse

  Scenario: Impossible de descendre sous le minimum
    Given un ventilateur avec un minimum de 1200 tr/min
    When je demande 500 tr/min
    Then la consigne envoyée est 1200 tr/min

  Scenario: Retour au mode automatique
    Given une vitesse fixe est appliquée
    When l'application quitte, plante, ou que la température dépasse le seuil
    Then le contrôle est rendu au mode automatique du constructeur
