-- 8146 — Socle 12, reste du lot AS6. Réf. : 12_ASSIDUITE.md AS-153, AS-228.
-- Une incohérence d'appel « traitée » est tracée comme une alerte close (elle ne réapparaît plus ce jour-là) ;
-- le rappel groupé de fin de journée des appels non faits est une relance automatique marquée « groupée », une seule par
-- intervenant et par jour. Additive, rejouable.

ALTER TABLE ent_asd_alerte DROP CONSTRAINT IF EXISTS ent_asd_alerte_kind_check;
ALTER TABLE ent_asd_alerte ADD CONSTRAINT ent_asd_alerte_kind_check
    CHECK (kind IN ('absence_apres_presence', 'non_arrivee', 'incoherence'));

-- Une colonne de plus plutôt qu'une nouvelle origine : les contrôles posés par 2251 restent tels quels, et son
-- rejeu ne heurte aucune ligne.
ALTER TABLE ent_appel_relance ADD COLUMN IF NOT EXISTS rappel_groupe BOOLEAN NOT NULL DEFAULT false;
DROP INDEX IF EXISTS ent_appel_relance_auto_uq;
CREATE UNIQUE INDEX ent_appel_relance_auto_uq
    ON ent_appel_relance (etablissement_id, creneau_id, jour) WHERE origine = 'automatique' AND NOT rappel_groupe;
CREATE UNIQUE INDEX IF NOT EXISTS ent_appel_relance_fin_journee_uq
    ON ent_appel_relance (etablissement_id, destinataire_user_id, jour) WHERE rappel_groupe;
