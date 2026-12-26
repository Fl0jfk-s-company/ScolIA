# Socle 48 — module mobile « Notes de frais » (photo du ticket) : livraison

Date : 2026-12-23. Lot CG-M1 (suite de CG6b). Le serveur et le web (dépôt et consultation du justificatif) sont livrés avec la PR 653, voir
`48_COMPTABILITE_CG6B_LIVRAISON.md`. Ici : le mobile seul, sans route serveur neuve.

## Livré (Android Kotlin/Compose et iOS SwiftUI)
- Module « Notes de frais », ordre 157, visible avec `achats.demander`, `achats.valider` ou `budget.voter`.
- « Mes notes » (liste, détail, soumettre, annuler avec motif) et « À valider » (voir le justificatif, valider, renvoyer, refuser avec motif).
- « Nouvelle » : une note de **plusieurs lignes**, dépenses (nature, date, libellé, montant TTC, TVA, **photo du ticket** : appareil photo,
  photothèque ou PDF) et **trajets kilométriques** (trajet, distance 1 à 5 000 km, puissance fiscale 1 à 50 CV). « Estimer l'indemnité »
  appelle `GET .../bareme/estimer`, information seule : le barème du serveur fait foi à l'enregistrement et à la soumission.
- Note ouverte (brouillon ou « à compléter », la sienne) : **joindre la pièce** d'une dépense sans justificatif et **ajouter une dépense ou
  un trajet**, par `PUT /comptabilite/notes-frais/{id}` qui remplace toutes les lignes : les lignes existantes sont renvoyées telles quelles
  (un trajet sans montant, le barème le recalcule), avec confirmation avant envoi.
- Web : « Joindre le justificatif » sur une dépense d'une note ouverte (même `PUT`).
- La photo est redressée, réduite à 2 000 px et recompressée en JPEG (la position GPS n'est pas envoyée) puis déposée ; le serveur rend
  l'identifiant joint à la ligne. Android : fichier du cache supprimé après lecture, `FileProvider` (`<applicationId>.fichiers`), permission
  caméra demandée au moment de la photo. iOS : en mémoire seulement.
- Contrat : `contrat/mobile/routes.d/notes_frais.txt`. Tests : `NotesFraisTest.kt`, `NotesFraisTests.swift`.

## Limites
- Pas de modification ni de retrait d'une ligne déjà enregistrée (mobile et web : seulement ajout et pièce) ; comptabilisation, règlement
  et réglage du barème restent sur le web.
- Un justificatif déposé puis non rattaché reste dans le stockage de l'établissement (purge : socle 7).
- Pas de fixtures de contrat générées (`ContratModule`) : le décodage est testé sur des JSON écrits d'après les types serveur.
- Android et iOS : compilation et tests par la CI (aucun SDK dans l'environnement de rédaction).
