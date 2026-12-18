# Socle 48 — réceptions d'achats sur mobile : livraison (fiche CG-M1, tranche « réceptions »)

Module `RECEPTIONS_ACHATS` (Android Kotlin/Compose et iOS SwiftUI), registre de modules, ordre d'affichage 182, **sans route
serveur neuve** : il consomme `ent-api/src/comptabilite_achats.rs` (CG4). Visible au personnel qui a le droit
`achats.receptionner`.

- Liste des commandes émises ou reçues en partie ; bouton « Tout reçu conforme » : une ligne de réception par reste à
  recevoir, à la date du jour (Europe/Paris), avec une clé d'idempotence liée à l'intention ; les alertes du serveur
  (surlivraison, écarts) sont affichées.
- Routes : `GET /comptabilite/achats/commandes?etat=emise|partielle`, `GET …/commandes/{id}`,
  `POST …/commandes/{id}/receptions`. Contrat : `contrat/mobile/routes.d/receptions_achats.txt`, fixtures
  `contrat/mobile/receptions_achats/`, test `ContratModule` sur les deux plateformes.
- **Les demandes d'achat (créer, soumettre, valider, refuser, renvoyer) sont dans le module `DemandesAchat`** (PR 657),
  pas ici : ma première tranche couvrait les mêmes gestes et a été réduite pour ne pas faire doublon.
- Reste de CG-M1 : photographier une facture ou un justificatif (dépôt de fichier), réception avec écarts, bon à payer.

**Vérifié :** tests du noyau Kotlin en local. **Non compilé ici :** écran Compose et tout le Swift (CI Android et Mac).
