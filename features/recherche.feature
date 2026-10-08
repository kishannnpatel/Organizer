Feature: Recherche intelligente

  Scenario: Recherche par le sens
    Given un fichier indexé "2026-03 Facture électricité.pdf"
    When je cherche "ma facture d'énergie de mars"
    Then ce fichier fait partie des premiers résultats

  Scenario: L'index reste local
    When j'effectue une recherche avec l'IA cloud désactivée
    Then aucune requête réseau n'est émise
