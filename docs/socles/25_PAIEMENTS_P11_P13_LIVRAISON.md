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

## P14 : établissement public (migration 5516)
- **Régie** (PAY-233) : l'agent comptable (droit d'export) nomme le régisseur avec son agrément et un plafond d'encaisse. Refusé si le candidat est l'ordonnateur (direction, administrateur), si l'agent qui agrée est le régisseur, ou si le candidat ne peut pas encaisser. Seul le régisseur verse l'encaisse (espèces et chèques non annulés, moins les versements), jamais plus que l'encaisse ; la nomination ne se termine qu'à encaisse nulle.
- **Transmission à l'agent comptable** (PAY-235, R-P33) : la comptabilité propose (état de créance du jour), l'ordonnateur seul autorise la poursuite ou propose la non-valeur au conseil d'administration. Impossible si une procédure de surendettement est en cours.
- **Organismes payeurs** (PAY-222, R-P31) : somme attendue et délai de mandatement ; la relance à l'organisme n'est possible qu'après le délai. Le branchement sur les relances des familles reste à faire.
- Routes `/paiements/public/*`, page `/web/regie-publique`. Tout est refusé hors établissement public (régime de l'entité de facturation, jamais deviné).
- Non fait : export vers Op@le (PAY-234, format à confirmer [NV]) ; mobile (hors périmètre).

## Contre-revue : points moyens traités
Recharge en espèces du porte-monnaie : date du jour et plafond de 1 000 € par foyer et par jour, partagé avec le guichet ; motif interne de contre-passation masqué à la famille ; `/finances/reglements` exige le droit d'encaisser ; clés d'idempotence (5515) sur règlements et recharges, 409 au second envoi. Reste ouvert : mandat choisi par foyer et non par payeur, rejeu des débits échoués (relève du socle 40).
