Feature: Santé de la machine

  Scenario: Affichage des températures
    Given une machine qui expose 3 capteurs de température
    When j'ouvre le module Santé
    Then je vois les 3 capteurs avec leur nom et leur valeur

  Scenario: Alerte de température
    Given un seuil d'alerte de 90 °C pendant 2 minutes
    When le processeur reste à 95 °C pendant 2 minutes
    Then je reçois une notification avec les applications les plus gourmandes

  Scenario: Santé de la batterie
    Given un portable dont la batterie a 82 % de sa capacité d'origine et 412 cycles
    When j'ouvre le module Santé
    Then je vois "82 %" et "412 cycles"
