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
- **Réception avec écarts** : « Saisir un écart » charge le détail, propose par ligne « reçu conforme » et « en écart »
  (valeurs de départ : tout le reste conforme), une nature (manquant, abîmé, non conforme) et un commentaire (500 car. max.).
  Le noyau (`Achats.receptionAvecEcarts`) refuse une saisie incohérente (nombre invalide, rien saisi, écart sans nature) ; le
  serveur juge le reste (surlivraison, droit). Même route que « tout reçu conforme », clé d'idempotence distincte.
- **Hors périmètre mobile : photographier une facture.** `POST /comptabilite/achats/factures` attend un JSON structuré
  (`fournisseur_id`, `reference_fournisseur`, `date_facture`, lignes…) avec une simple référence de pièce ; il n'existe pas
  d'envoi de fichier adapté à l'appareil photo, et la saisie d'une facture est une tâche complexe (D-003) : elle reste sur le
  web. À rouvrir si le serveur gagne un dépôt de pièce justificative.
- Reste de CG-M1 : bon à payer (web).

**Vérifié :** tests du noyau Kotlin en local. **Non compilé ici :** écran Compose et tout le Swift (CI Android et Mac).

## Visa des factures fournisseurs (CG-M1, tranche « visa »)

- **Implémenté + testé en local (cœur Android, 396 tests verts)** ; cœur iOS et écrans Android/iOS écrits sur le modèle des réceptions, **non compilés ici** (pas de Swift ni de SDK Android dans l'environnement : la CI mobile tranche).
- Module « Factures à viser » (ordre 156), visible avec `factures_fournisseurs.valider` ou `budget.voter` : liste des factures `rapprochee` et `bon_a_payer_1`, détail (lignes, rapprochement), **bon à payer** (confirmation, clé d'idempotence) et **ouverture d'un litige** avec motif (≥ 5 caractères). Le litige exige `factures_fournisseurs.gerer` côté serveur : sinon le serveur refuse et l'écran affiche le message.
- Routes : `GET /comptabilite/achats/factures[/{id}]`, `POST …/bon-a-payer`, `POST …/litige` (contrat dans `contrat/mobile/routes.d/factures_a_viser.txt`, fixtures dans `contrat/mobile/factures_a_viser/`). Aucune route nouvelle : le serveur décide de tout (seuil de direction, déposant ≠ viseur, R-CG23).
- **Reste, hors cette tranche** : photographier une facture (dépôt de pièce, dépend des routes CG20 de la PR 497, non versée) et écran de validation à deux couches (CG21b).

## Photo de facture (CG-M1, tranche « dépôt »)

- **Implémenté + cœur Android testé en local** ; écrans Android/iOS et cœur iOS **non compilés ici** (la CI mobile tranche). Parcours sur appareil (appareil photo, sélecteur) non joué.
- Module « Photo de facture » (ordre 157), droit `factures_fournisseurs.deposer` ou `.gerer` : prendre ou choisir une image, type de pièce, envoi à `POST /comptabilite/pieces` (canal `mobile`, clé d'idempotence). L'image est redressée, réduite à 2500 px et réencodée en JPEG (sans métadonnées) ; le fichier temporaire est effacé aussitôt lu.
- Sans OCR (Q-CG47), une photo n'est pas lue automatiquement : la saisie se fait sur l'écran web à deux couches.
