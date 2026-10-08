Feature: Serveur MCP

  Scenario: Un agent obtient un plan
    When un client MCP demande un plan pour le dossier Téléchargements
    Then il reçoit un plan
    And aucun fichier n'a été déplacé

  Scenario: Pas d'exécution depuis MCP
    When un client MCP tente d'exécuter un plan
    Then l'outil n'existe pas ou renvoie un refus
    And l'utilisateur doit valider le plan dans l'app
