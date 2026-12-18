# Socle 49 (paie) — livraison du lot RH3b : acquisition, congés décomptés, heures, régularisation d'annualisation

Migration 2987 (+3 tables RLS : `ent_rh_regle_acquisition`, `ent_rh_heure`, `ent_rh_regularisation_periode`). Code : `paie_rh3b.rs`, fonctions pures dans `domain-eleve::paie_rh` ; tests : `tests_paie_rh3b` (4) et 2 tests purs.

- **Règle d'acquisition paramétrée** (`rh.temps.gerer`) : quantité mensuelle, plafond, assimilation des absences, **source obligatoire**, période sans chevauchement. Aucune valeur réglementaire dans le code : tout est [NV] tant que le juriste (Q-RH5) n'a pas validé.
- **Acquisition mensuelle idempotente** (R-RH14) : un mouvement par (salarié, type, mois), imposé par un index unique de la base ; prorata des jours calendaires sous contrat, arrondi au demi supérieur, rognée au plafond ; mois futur refusé ; rejeu sans effet.
- **Congés** : la demande reste au socle 15. `rh_decompter_conge_a` décrémente une seule fois par absence validée (jours ouvrés), `rh_recrediter_conge_a` recrédite une seule fois si l'absence est annulée. Un congé hors solde n'est pas bloqué (avertissement, le juriste tranche).
- **Heures** (RHP-145 à 147) : demande par la gestion, validation ou refus motivé par `rh.temps.valider`, **jamais pour soi-même** (R-RH22) ; contenu immuable et suppression interdite par déclencheur ; annulation d'une validée.
- **Régularisation d'annualisation** (RHP-149) : proposée pour un régime annualisé terminé (une seule par régime), les heures faites étant les acquisitions du compteur `heures_annualisees` dans la période ; décision motivée de la validation, jamais appliquée seule. L'écran et le calcul de paie (RH13b) la consomment.
- **Journal RH** : nouveaux gestes ajoutés par la fonction SQL `ent_rh_journal_autoriser`, qui fusionne avec la liste en place (indépendant de l'ordre des lots concurrents).

Hors lot : routes HTTP et écrans (RH-W1/W3), contrôle du contingent (RH4b), indemnité de congés et provision (RH13b), absences non assimilées selon la loi 2024 (paramètre `assimile_absences` posé, calcul [NV] à venir).
