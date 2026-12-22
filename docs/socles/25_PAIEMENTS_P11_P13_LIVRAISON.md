# Socle 25, lots P11 et P13 : livraison

Statut : implémenté et testé en unitaire ; les tests avec base sont ignorés sans Postgres local (non validé en base).

## P11 : pilotage agrégé des paiements
- `GET /paiements/pilotage` (droit `facturation.pilotage`) : prévisionnel par mois, rejets des trois derniers mois par motif, impayés par ancienneté. Aucun nom. Sous 5 pièces (`SEUIL_DIFFUSION`), le montant d'une tranche est masqué.
- Web : `/web/pilotage-paiements`, lien depuis Finances.

## P13 : surendettement (PAY-213 à PAY-215, R-P25)
- Migration 5514, table `ent_pay_surendettement`. La déclaration (comptabilité) fige l'état de créance du foyer à la date de recevabilité ; la date du BODACC se pose une fois ; la décision (plan, mesures, effacement, rétablissement) exige le droit d'export (direction) et, pour l'effacement, le montant perdu.
- Répartition des paiements : ce qui a été réglé avant la recevabilité couvre les échéances dans l'ordre ; ce qui l'est depuis ce jour couvre d'abord les échéances **non gelées**, la plus ancienne en premier. Une facture en partie gelée se relance pour sa seule part exigible.
- Effet sur le prélèvement : les échéances antérieures ou égales à la recevabilité sont écartées (`dossier_suspendu`) ; les postérieures restent prélevables. Les relances du foyer sont suspendues tant que la procédure court.
- Routes : `GET/POST /paiements/surendettement`, `POST /paiements/surendettement/{id}/bodacc`, `POST /paiements/surendettement/{id}/decision`. Web : `/web/surendettement`.
- Hors périmètre : pièce du dossier de la commission (socle 7), mobile (tâche complexe, reste sur le web).

## Correctifs de contre-revue inclus
Lot déjà généré non annulable, IBAN revérifié au remboursement, doublons d'import de relevé écartés. Restent ouverts : mandat choisi par foyer et non par payeur, recharge espèces du porte-monnaie hors caisse, motif interne visible des familles, clés d'idempotence, rejeu des débits échoués.
