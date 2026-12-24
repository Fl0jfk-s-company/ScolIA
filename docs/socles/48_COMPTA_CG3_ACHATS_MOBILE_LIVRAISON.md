# Comptabilité CG3 — demandes d'achat, mobile (livraison)

**Statut : implémenté et testé en local (cœur Kotlin, fixtures Rust) ; écrans Compose/SwiftUI et tests Swift vérifiés par la CI. Ni validé ni prêt pilote.**

## Périmètre
Module « Demandes d'achat » (ordre 155), Android et iOS, pour le personnel qui a `achats.demander`, `achats.valider` ou
`budget.voter`. Le serveur existait (`ent-api/src/comptabilite_achats.rs`) : aucune route nouvelle, aucune migration.
Conception : CGA-150 (créer une demande, web et mobile) et CGA-156 (valider une demande de son pôle, mobile).

- **Mes demandes** : liste (à compléter et brouillons d'abord), détail avec lignes, contrôles et historique.
- **Nouvelle** : objet, un article (quantité, prix HT), fournisseur suggéré, lieu, justification ; enregistrée en brouillon
  après confirmation, puis « Soumettre » (confirmation).
- **À valider** (responsable de pôle, direction) : détail avec disponible budgétaire, dépassement, doublon probable, devis
  requis, niveau requis ; « Valider », « Renvoyer » (motif), « Refuser » (motif). Valider un dépassement exige un motif.
- « Annuler la demande » (motif) tant qu'elle n'est pas validée.

## Sécurité
- Le serveur juge tout : droit, jamais sa propre demande, niveau requis, motifs obligatoires. Son refus s'affiche tel quel.
- Chaque geste passe par une confirmation et une clé d'idempotence par intention ; coupure réseau : message dédié invitant
  à actualiser avant de recommencer. Lecture directe, aucune copie hors ligne ; dialogue sécurisé (Android), capture masquée (iOS).

## Reste sur le web
Catalogue d'articles, plusieurs lignes et pièces jointes, devis, commandes, réception (scan du bon), factures. À étudier
ensuite côté mobile : photo jointe à une demande, réception par scan, consultation du disponible par compte.

## Contrat
`GET/POST /comptabilite/achats/demandes`, `GET …/{id}`, `POST …/{id}/{soumettre|valider|refuser|renvoyer|annuler}` ;
fixtures `contrat/mobile/demandes_achat/{mes_demandes,detail,creer,valider}.json` produites par un test Rust
(`comptabilite_achats::tests_contrat_mobile`) et décodées par les vrais clients Kotlin et Swift.
