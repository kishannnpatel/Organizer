Feature: Moteur de décision

  Scenario: Une règle suffit, l'IA n'est pas appelée
    Given une capture d'écran
    When elle est classée
    Then la décision vient de l'étage "règles"
    And aucun appel au LLM n'est fait

  Scenario: La ressemblance avec mes rangements passés
    Given j'ai rangé moi-même 5 fichiers "releve-banque-*.pdf" dans "Banque/"
    When un fichier "releve-banque-octobre.pdf" arrive
    Then la proposition est "Banque/" et vient de l'étage "embeddings"
    And "Pourquoi ?" montre les fichiers similaires

  Scenario: Confiance basse jamais exécutée seule
    Given le type de décision "factures" est au niveau d'autonomie 2
    When une proposition de ce type a une confiance basse
    Then elle m'est demandée au lieu d'être exécutée

  Scenario: Réponse du LLM invalide
    Given le LLM renvoie un JSON qui ne respecte pas le schéma
    When la proposition est traitée
    Then aucune action n'est proposée pour ce fichier
    And il est marqué "à classer à la main"
