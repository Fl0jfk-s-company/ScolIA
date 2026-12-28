-- 7220 — Socle 19, AG6b : retrait d'une séance type. Une séance déjà positionnée (refus, retrait) est
-- désactivée et garde son historique ; son rang redevient libre. Rejouable.

ALTER TABLE ent_agenda_seance_type ADD COLUMN IF NOT EXISTS actif BOOLEAN NOT NULL DEFAULT true;
ALTER TABLE ent_agenda_seance_type DROP CONSTRAINT IF EXISTS ent_agenda_seance_type_rang_uq;
CREATE UNIQUE INDEX IF NOT EXISTS ent_agenda_seance_type_rang_actif_uq
    ON ent_agenda_seance_type (etablissement_id, programme_id, niveau_id, rang)
    WHERE actif;
