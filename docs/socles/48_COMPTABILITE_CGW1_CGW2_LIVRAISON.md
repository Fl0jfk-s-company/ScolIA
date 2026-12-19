# Socle 48 — écrans web des achats (CG-W1 fournisseurs, CG-W2 demandes, commandes, réceptions)

**Niveau : implémenté + testé en local (formatage, Clippy `-D warnings` SSR et wasm32, tests unitaires). Non validé par Florian, pas prêt pilote.**

## Livré
- `ent-web-api/src/comptabilite_achats.rs` : client typé des routes `/comptabilite/fournisseurs` et `/comptabilite/achats/*` (CG5, CG3, CG4) ; paramètres de requête encodés (test).
- `ent-web-app/src/modules/comptabilite_achats/` :
  - `modele.rs` : logique d'écran pure et testée (libellés, phrases lisibles sans la couleur, contrôle de saisie, motifs exigés comme au serveur, conversion euros → centimes, TVA en points de base, saisie de réception sans les lignes vides) ;
  - `fournisseurs.rs` (`/web/comptabilite/fournisseurs`) : attestations de vigilance à renouveler, liste filtrée, fiche (contacts, coordonnées bancaires **masquées**, doublons), proposition d'IBAN, **contre-appel consigné**, validation/refus par un second valideur, vigilance, blocage motivé, déblocage, archivage, création avec case de vérification du doublon ;
  - `achats.rs` (`/web/comptabilite/achats`) : mes demandes, nouvelle demande à lignes multiples, file « à valider », détail (alertes de contrôle en phrases : dépassement, doublon, deux devis, niveau direction ; disponible par compte ; devis ; historique), soumission avec dérogation, décisions motivées, commandes (création depuis des demandes validées, envoi, annulation et solde motivés, engagements), réception avec écarts typés, reliquats en retard.
- Navigation : « Fournisseurs » (`fournisseurs.gerer`) et « Achats » (`achats.demander|valider|commander|receptionner`) ; test de navigation (aucun rôle par défaut, jamais un parent).

## Règles d'écran respectées
Aucune règle métier côté navigateur (droits, séparation des tâches, seuils, carence, disponible : le serveur décide, l'écran traduit les refus) ; **aucun IBAN complet affiché** (le clair part au serveur à la proposition et ne revient jamais) ; aucun nom d'élève ni de famille ; boutons d'écriture masqués tant que le moteur de droits n'a pas répondu ; une écriture à la fois ; 401 → reconnexion.

## Hors lot (à faire)
- Écrans CG-W3 (boîte de factures, rapprochement, litiges), CG-W4 (lots de paiement, trésorerie), CG-W5/W6 (livres, lettrage, clôture, comptes annuels, immobilisations) : dépendent des PR serveur 497, 611/480, 508, 490, 455 encore ouvertes ; les routes de factures et de lots (CG6, CG7a) sont déjà sur ENT et seront câblées dans un second morceau.
- Mobile CG-M1 (photo d'une facture, visa, mes demandes, réceptions) : après CG20 (PR 497).
- Pas encore de test contre le vrai backend (`ent-web-server/tests`) ni de passage axe-core / lecteur d'écran : à faire en recette.
