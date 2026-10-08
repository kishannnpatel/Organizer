Feature: Assistant « Demander à l'IA »

  Scenario: Retrouver un fichier par une phrase qu'il contient
    Given un fichier "Notes/maison.txt" qui contient "Code Wi-Fi de la box : chaton42"
    When je demande "Quel fichier contient « code wifi » ?"
    Then la réponse donne le chemin complet de "maison.txt"
    And un extrait qui contient "chaton42"

  Scenario: Savoir où est passé un fichier rangé le mois dernier
    Given "Facture EDF mars.pdf" a été rangé dans "Factures/"
    When je demande "où est passée ma facture d'électricité ?"
    Then la réponse donne "Factures/Facture EDF mars.pdf" et la date du rangement

  Scenario: Où sont mes applications
    Given une application "Calculette.app" dans le dossier rangé
    When je demande "Où sont mes applications ?"
    Then la réponse donne son chemin et rappelle qu'une application n'est jamais déplacée

  Scenario: Claude ne peut rien faire d'autre que chercher
    Given Claude demande un outil "supprimer_fichier"
    Then l'outil est refusé et aucun fichier n'est modifié

  Scenario: Rien ne part vers Claude sans accord
    Given une clé d'API enregistrée mais la case d'accord décochée
    When je pose une question
    Then le moteur local répond et aucune requête réseau n'est émise

  Scenario: Un document sensible ne part jamais vers Claude
    Given "rib.txt" contient un IBAN valide
    When Claude cherche un texte de ce fichier
    Then le chemin lui est donné mais pas l'extrait
