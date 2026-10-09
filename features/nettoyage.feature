Feature: Dossiers oubliés

  Scenario: Un vieux dossier encore utilisé n'est pas oublié
    Given un dossier créé il y a 5 ans
    And un fichier de ce dossier ouvert il y a 1 mois
    When je lance la revue avec un seuil de 2 ans
    Then ce dossier n'apparaît pas dans les dossiers oubliés

  Scenario: La fiabilité de la date est affichée
    Given un dossier dont la date de dernière ouverture est indisponible
    When il apparaît dans la revue
    Then l'interface indique que la date de modification a été utilisée à la place

  Scenario: La suppression passe par la corbeille native
    Given j'ai validé la mise à la corbeille d'un dossier
    When l'action est exécutée
    Then le dossier se trouve dans la corbeille du système
    And la corbeille n'est pas vidée

  Scenario: Les photos personnelles ne sont jamais proposées à la corbeille
    Given un dossier oublié contenant des photos personnelles
    When l'IA fait sa proposition
    Then la proposition est "Ranger" ou "Archiver"

  Scenario: Archiver sans perte
    Given j'ai validé l'archivage d'un dossier
    When l'action est exécutée
    Then l'archive existe et son contenu est identique au dossier
    And le dossier d'origine n'est retiré qu'après cette vérification

  Scenario: Confirmation renforcée
    Given j'ai coché 60 éléments à mettre à la corbeille
    When je clique sur "Appliquer"
    Then un récapitulatif me demande une seconde confirmation

  Scenario: Dossiers vides
    Given un dossier "Projet abandonné/maquettes" sans aucun fichier
    And un dossier "Seulement Finder" qui ne contient qu'un ".DS_Store"
    When je cherche les dossiers vides
    Then je vois "Projet abandonné" et "Seulement Finder", jamais un dossier d'un dépôt git ni un dossier caché
    When je les mets à la corbeille
    Then ils vont dans la corbeille du système, même créés aujourd'hui, et « Annuler » les remet en place

  Scenario: Un fichier arrivé entre-temps sauve le dossier
    Given un dossier vide proposé à la corbeille
    When un fichier y apparaît avant que je valide
    Then le dossier n'est pas mis à la corbeille
