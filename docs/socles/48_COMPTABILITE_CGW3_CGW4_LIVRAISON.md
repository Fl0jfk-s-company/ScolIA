# Socle 48 — écrans web des factures fournisseurs (CG-W3) et des paiements (CG-W4)

**Niveau : implémenté + testé en local (formatage, Clippy `-D warnings` SSR et wasm32, tests unitaires). Non validé par Florian, pas prêt pilote.**

## Livré
- `ent-web-api` : méthodes `cg_factures` … `cg_annuler_lot` (routes CG6 et CG7a déjà sur ENT).
- `modules/comptabilite_factures` :
  - `/web/comptabilite/factures` : liste filtrée par état, détail (lignes, rapprochement à trois voies en phrases, blocage doublon ou IBAN imprimé différent expliqué, décisions, litiges et échanges), dépôt manuel (fournisseur, commande rapprochée, avoir, lignes, IBAN imprimé masqué ensuite), rapprochement, acceptation d'écart motivée, déblocage motivé, bon à payer (premier visa `factures_fournisseurs.valider`, second `budget.voter`), litige (ouverture, échanges, clôture), annulation motivée ;
  - `/web/comptabilite/paiements` : compte émetteur (masque), factures à payer avec la raison de toute exclusion (IBAN absent ou en carence, déjà en lot), préparation d'un lot, soumission, **validation avec ré-authentification par mot de passe** (jamais conservé), fichier SEPA téléchargeable (identique à chaque appel), constat de la remise ; **un lot dont le fichier est généré est dit « fichier généré, non remis », jamais payé**.
- Droits d'affichage alignés sur le serveur (débloquer = `valider` ; fichier et remise = `paiements_fournisseurs.valider` ; second visa = `budget.voter`) ; états proposés alignés sur ceux acceptés par le serveur (contre-revue indépendante, onze constats traités).
- Navigation : « Factures fournisseurs » et « Paiements fournisseurs », avec test.

## Hors lot
- Boîte de factures à deux couches, lecture OCR et dépôt par photo ou courriel (CG20/CG21, PR 497), tableau de trésorerie et rapprochement bancaire (CG7b, PR 611), livres, lettrage, clôture, comptes annuels, immobilisations (PR 490, 508, 455) : écrans à faire après leur versement.
- Mobile CG-M1. Pas de test contre le vrai backend ni axe-core / lecteur d'écran (à la recette).
