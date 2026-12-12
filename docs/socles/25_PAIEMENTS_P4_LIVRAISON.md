# Socle 25, lot P4 — R-transactions SEPA (livraison)

**Migration :** `5507_paiements_p4_rtransactions.sql` (plage 5500–5599 ; 5503 reste réservée à P1d, 5504 est P2, 5505–5506 P3). **Dépend de :** P3b (PR 506, elle-même empilée sur la PR 500). Une seule PR : serveur, web et mobile.

## Ce qui est livré

### Le fait : `ent_pay_rtransaction` (ajout seul)
Une R-transaction par prélèvement (reject, return, refund, reversal, revocation) : motif ISO **du référentiel versionné** (`REFERENTIEL_VERSION`, conservé avec le fait), dates (règlement, avis), délai en jours ouvrés TARGET, fenêtre du remboursement, suite donnée, **explication écrite au payeur**, journal financier, événement `paiements.rtransaction_*` (identifiants seulement, ni IBAN ni montant). Ni modification ni suppression (déclencheur).

### Les cinq natures
- **reject** (avant règlement, prélèvement exporté) : prélèvement `rejete`, échéance rouverte, avis expliqué au payeur. **Retour au paiement manuel** si le motif est définitif ou au deuxième rejet imputable à la famille sur 365 jours (paramètre `rejets_avant_manuel`), **expliqué** ; jamais pour une cause de l'établissement (BE05, FF05, DT01…).
- **return** (≤ 5 jours ouvrés après règlement) : **contre-passation** de l'encaissement (écriture négative liée à l'encaissement d'origine, même facture, montant exactement opposé, une seule fois), facture soldée **rouverte**, lettrage défait (code conservé dans le fait), quittance annulée par une **pièce d'annulation** (`ent_pay_quittance_annulation`), pièce comptable de contre-passation (411/512) par l'export existant. Au-delà de 5 jours ouvrés, l'écran dit que c'est un remboursement.
- **refund** : 8 semaines (sans condition) ou 13 mois (non autorisé), refus au-delà. **Mandat suspendu**, **enquête** (`ent_pay_rtr_enquete`) : on joint la **preuve de signature** du mandat (mode, instant, empreinte du texte signé), puis conclusion N3 : fondée → mandat révoqué ; non fondée → mandat réactivé, **seulement avec preuve jointe** (contrainte en base). **Aucune relance automatique pendant 10 jours** (`ent_pay_relances_suspendues`, branchée sur la proposition et la confirmation des relances).
- **reversal** (erreur de l'établissement, N3, ≤ 5 jours ouvrés) et **revocation** (ligne ou lot entier, N3, au plus tard la veille ouvrée du règlement) : motif écrit obligatoire, imputables à l'établissement (aucun frais, jamais comptés contre la famille). Un lot remis dont plus aucun prélèvement n'est en cours s'**annule** (tout rejeté ou révoqué) ou passe à **exécuté** (corps de `ent_pay_lot_garde` repris).
- **Frais de rejet : 0 par défaut** (Q-F21). Un seul point d'entrée (`facturer_frais`, désactivé) ; la règle « jamais sur une cause de l'établissement » est testée à part.
- **Re-présentation** : `POST /paiements/rtransactions/{id}/representation` crée une **pré-notification spécifique** (jour choisi, délai respecté, preuve in-app et e-mail) ; refusée si la famille est au paiement manuel ou si le mandat n'est plus utilisable.
- **FRST** : un mandat touché par une R-transaction est compté comme « ayant servi » : le prélèvement suivant n'est pas `FRST`.

### Reprises de l'existant
- `traiter_rejet_for_actor` (route historique de rejet) passe par le même moteur : même comportement, motif du référentiel, fait conservé.
- Les encaissements acceptent une écriture **négative** liée (contrainte et déclencheur) ; les sommes existantes restent des sommes simples. Les exports (comptabilité, export comptable) ne reprennent que les encaissements positifs : la contre-passation y passe par la pièce de rejet existante (pas de double écriture).

### Routes (`/paiements/…`)
`GET|POST /rtransactions`, `GET /rtransactions/{id}`, `POST /rtransactions/revocation-lot`, `POST /rtransactions/{id}/representation`, `POST /rtransactions/{id}/enquete/preuve`, `POST /rtransactions/{id}/enquete/conclusion`, `GET /referentiel-motifs`, `GET /mes-incidents` (famille : payeur seul, ni IBAN ni motif interne).

### Droits
Avis de la banque (reject, return, refund), pièces jointes et représentation : `facturation.gerer` ; gestes de l'établissement, révocation de lot et conclusion d'enquête : `facturation.exporter` (N3). La bascule vers `paiements.*` se fait **une seule fois** au lot P1d.

### Web
`/web/incidents-prelevement` (comptabilité) : formulaire d'avis (lot, prélèvement, nature, motif du référentiel, date), révocation du lot, liste des incidents avec explication envoyée, enquête (preuve, conclusion), représentation. Bloc « Incidents de prélèvement » dans `/web/mes-prelevements` (famille).

### Mobile (Android et iOS, famille)
Section « Incidents de prélèvement » du module Prélèvements : pourquoi, et ce qui se passe maintenant (`Prelevements.kt` / `Prelevements.swift`, `GET /paiements/mes-incidents`). Tout le reste (avis, enquête, représentation) : web (D-003).

## Reste à faire (hors P4)
- Relevés bancaires (P5a) : l'avis de la banque se saisit à la main tant que camt.054 n'est pas importé ; le rapprochement automatique des R-transactions vient avec P5b.
- Alerte au comptable d'un avis qui approche de la limite (5 jours ouvrés) ; pièce de règlement d'une quittance de remplacement après re-présentation réussie.
- Plan d'apurement (P6) : le code `plan_apurement` du lot reste réservé.
- Quittances stockées (P1d) : la pièce d'annulation vise les quittances existantes (`ent_fac_quittance`).

## Tests
- `paiements_rtransactions` (5 tests purs) : référentiel, jours ouvrés et fenêtres, retour au manuel, frais, explication.
- `tests_paiements_p4` (5 tests sur base) : rejet et suite (manuel, représentation, cloisonnement) ; cause de l'établissement et FRST ; retour (contre-passation, facture rouverte, lettrage, quittance, falsification refusée) ; remboursement (mandat suspendu, enquête, relances, preuve) ; reversal et revocation.
- Web : `modules::incidents_prelevement::modele` (3 tests). Mobile : `PrelevementsTest` (Kotlin) et `PrelevementsTests` (Swift) étendus.
