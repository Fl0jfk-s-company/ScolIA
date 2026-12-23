# Socle 48 — module mobile « Notes de frais » (photo du ticket) : livraison

Date : 2026-12-23. Lot CG-M1 (suite de CG6b). Le serveur et le web (dépôt et consultation du justificatif) sont livrés avec la PR 653, voir
`48_COMPTABILITE_CG6B_LIVRAISON.md`. Ici : le mobile seul, sans route serveur neuve.

## Livré (Android Kotlin/Compose et iOS SwiftUI)
- Module « Notes de frais », ordre 157, visible avec `achats.demander`, `achats.valider` ou `budget.voter`.
- « Mes notes » (liste, détail, soumettre, annuler avec motif) et « À valider » (voir le justificatif, valider, renvoyer, refuser avec motif).
- « Nouvelle » : une dépense (nature, date, libellé, montant TTC, TVA) avec **photo du ticket** (appareil photo, photothèque ou PDF).
- La photo est redressée, réduite à 2 000 px et recompressée en JPEG (la position GPS n'est pas envoyée) puis déposée ; le serveur rend
  l'identifiant joint à la ligne. Android : fichier du cache supprimé après lecture, `FileProvider` (`<applicationId>.fichiers`), permission
  caméra demandée au moment de la photo. iOS : en mémoire seulement.
- Contrat : `contrat/mobile/routes.d/notes_frais.txt`. Tests : `NotesFraisTest.kt`, `NotesFraisTests.swift`.

## Limites
- Une seule dépense par note ; pas de trajet kilométrique ni d'ajout de pièce à une note existante (web).
- Pas de fixtures de contrat générées (`ContratModule`) : le décodage est testé sur des JSON écrits d'après les types serveur.
- Compilation et tests : par la CI (le build Android et Swift n'existent pas dans l'environnement de rédaction).
