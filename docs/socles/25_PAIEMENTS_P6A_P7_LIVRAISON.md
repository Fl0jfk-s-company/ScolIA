# Socle 25, lots P6a et P7 : situations de recouvrement, crédits et remboursements (livraison)

**Migrations :** `5509_paiements_p6a_situations.sql` et `5510_paiements_p7_credits_remboursements.sql` (plage 5500–5599 ; 5508 reste à P5). **Dépend de :** P4 (PR 513, elle-même empilée sur P3, PR 506). Une seule PR : serveur, web et mobile.

## P6a : situations et relances

- **Situation** (`ent_pay_situation`) : posée par la comptabilité sur un foyer, jamais déduite : `oubli`, `contestation`, `plan`, `difficulte`, `deuil`, `conflit_parental`, `procedure`. Ajout puis clôture motivée, rien d'autre ne change, rien ne se supprime (déclencheur). Une situation ouverte par foyer et par code.
- **Suspension** : toute situation autre que `oubli` suspend les relances du foyer. La fonction SQL `ent_pay_relances_suspendues` (P4) la prend en compte : la **proposition** (`proposer_relances`) saute le foyer et la **confirmation** (`decider_relance`) est refusée. La clôture lève la suspension le jour même.
- **Palier 3 ou 4** : confirmation réservée au N3 (`facturation.exporter`), décision de la direction.
- **Plage calme (S-176)** : à partir du palier 2, jamais un vendredi ni la veille d'un jour non ouvré (calendrier TARGET existant de P3b) ; refus à la confirmation, avec le message qui dit quoi faire.
- **Alerte de prescription (R-P14)** : échéances impayées depuis 18 mois ou plus, en lecture seule (`GET /paiements/alertes-prescription`) ; rien ne part seul.
- Pas de frais de relance (inchangé : `facturer_frais` reste désactivé). La notification de relance reste adressée aux seuls payeurs du foyer.

## P7 : crédits et remboursements

- **Crédit** (`ent_pay_credit`) : naît **une fois par source** : trop-perçu d'un règlement (`ent_fin_reglement.non_impute_centimes`), avoir non imputé, ou geste motivé (excédent de bourse ou de voyage, caution, départ). Reprise idempotente des trop-perçus et avoirs (`POST /paiements/credits/reprise`). Montant et source ne changent jamais.
- **Mouvements** (`ent_pay_credit_mouvement`, ajout seul) : imputation, remboursement (réservé dès la demande), restitution (demande annulée). Le déclencheur impose : somme ≤ crédit, et **imputation seulement sur une pièce du même foyer**. Le reste d'un crédit est `ent_pay_credit_reste`.
- **Vue du compte** : le « crédit » du compte d'un foyer retire désormais ce qui a été imputé ou remboursé (trop-perçus et avoirs), donc plus de double comptage.
- **Imputation** : action du **payeur** (`POST /paiements/mes-credits/{id}/imputation`) sur une facture émise de son foyer ; encaissement `autre` (référence `credit:N`), lettrage et solde par le chemin existant. Le personnel ne l'impose pas.
- **Remboursement** : demandé par le payeur ou par la comptabilité ; **virement** seulement vers l'IBAN d'un **mandat actif du même foyer** (jamais saisi ici, masqué à l'affichage, contrainte en base) ; **chèque** sinon. Parcours `a_valider → (attente_seconde_validation) → valide → remis → execute`, ou `annule` (avant la remise, le montant revient au crédit). **N3** pour valider, **seconde validation par une autre personne** au-delà du seuil des lots de prélèvements (`lot_seuil_seconde_validation_centimes`, 50 000 € par défaut : même paramètre que P3b), le demandeur ne valide jamais sa propre demande. « Remis » est posé par le geste de remise (référence du dépôt), « exécuté » par constat (date de valeur, mention « constaté sans relevé » par défaut).
- **Dormance** : `POST /paiements/credits/dormants` marque les crédits d'un foyer parti.
- **Crédit et annulation d'un règlement** : le crédit « prélèvement en trop » est plafonné par le trop encaissé **actuel** de sa pièce : si le chèque qui faisait double emploi est annulé, il retombe à zéro. S'il est déjà sorti (imputé, réservé, remboursé) :
  - *erreur de saisie* : annulation refusée tant que le crédit n'est pas rendu ;
  - *chèque impayé* : **jamais refusé pour ce motif**, la banque a tranché. Les remboursements pas encore remis s'annulent d'eux-mêmes ; ce qui est vraiment sorti redevient dû par le foyer (encaissement négatif sur la pièce, `reprise_credit_id`, et mouvement `reprise` du crédit), au journal et en écriture inverse. Seul cas à préparer : un foyer sans aucune facture, il faut d'abord émettre la pièce qui portera ce montant.
  - Limites : la part reprise au-delà du total de la facture est dans le solde du compte, sans échéance propre (ni prélevée ni relancée seule) ; le rejet d'un **prélèvement** dont le crédit est déjà sorti reste à traiter.
- Événements `paiements.situation_*`, `paiements.credit_*`, `paiements.remboursement_*` : identifiants seulement, ni montant ni IBAN. Journal financier à chaque geste.

## Routes (`/paiements/…`)

`GET|POST /situations`, `POST /situations/{id}/cloture`, `GET /alertes-prescription`, `GET|POST /credits`, `POST /credits/reprise`, `POST /credits/dormants`, `POST /credits/{id}/remboursement`, `GET /remboursements`, `POST /remboursements/{id}/validation|remise|execution|annulation`, `GET /mes-credits`, `POST /mes-credits/{id}/imputation|remboursement`.

## Droits

Lecture : `facturation.lire`. Gestes : `facturation.gerer`. Validation et remise des remboursements, palier 3 ou 4 : `facturation.exporter` (N3). La bascule vers `paiements.*` se fait **une seule fois** au lot P1d.

## Web et mobile

- Web : `/web/recouvrement` (comptabilité : situations, alertes de prescription, crédits, remboursements avec validation, remise, exécution, annulation) et bloc « Mes crédits » dans `/web/mes-prelevements` (imputer sur une pièce, me rembourser par virement ou chèque).
- Mobile (Android et iOS, famille) : section « Mes crédits » du module Prélèvements, en lecture (reste, état d'un remboursement en mots de la famille). Imputer et demander un remboursement restent sur le web (D-003).

## Tests

- `paiements_recouvrement` (6 tests purs) : situations qui suspendent, plage calme, N3 des paliers, prescription, seuil.
- `tests_paiements_p6a_p7` (6 tests sur base) : situation qui suspend et se clôt ; palier 3 en N3 et alerte de prescription ; crédit né une fois, jamais dépassé, immuable ; imputation par le payeur seulement, jamais sur un autre foyer ; remboursement par virement (IBAN masqué, validation, remise, exécution, annulation, mandat suspendu) ; seconde validation par une autre personne.
- Web : `modules::recouvrement::modele` (4 tests). Mobile : `PrelevementsTest` (Kotlin) et `PrelevementsTests` (Swift) étendus (non exécutés dans cet environnement, voir PR).

## Reste à faire (hors P6a et P7)

- **Fichier de virements sortants pain.001** et son contrôle XSD : le remboursement par virement est préparé, validé et suivi, mais le fichier se dépose pour l'instant à la main sur le portail bancaire. À brancher sur le moteur de double validation du socle 48 (CG7a, PR 485) une fois versé, sans le dupliquer.
- Rapprochement du remboursement exécuté avec le relevé (P5b).
- Parcours de relance P6a au-delà des situations : proposition à J-3 et plage calme du 8, texte des relances, dossier de médiation et mise en demeure (P6c), plans d'apurement signés (P6b).
- Remboursement d'un paiement par carte (P8, bloqué : prestataire).
