-- 8202 — Socle 31, AU5 : le gel général retient aussi les envois automatiques, famille par famille (relances,
-- rappels, résumés). Les envois retenus sont libérés ou abandonnés à la main. Additive, rejouable.
ALTER TABLE ent_auto_gel ADD COLUMN IF NOT EXISTS gel_relances BOOLEAN NOT NULL DEFAULT true;
ALTER TABLE ent_auto_gel ADD COLUMN IF NOT EXISTS gel_rappels BOOLEAN NOT NULL DEFAULT true;
ALTER TABLE ent_auto_gel ADD COLUMN IF NOT EXISTS gel_resumes BOOLEAN NOT NULL DEFAULT true;

ALTER TABLE ent_notification_envoi DROP CONSTRAINT IF EXISTS ent_notif_envoi_statut_chk;
ALTER TABLE ent_notification_envoi ADD CONSTRAINT ent_notif_envoi_statut_chk
    CHECK (statut IN ('en_attente', 'envoi', 'envoye', 'simule', 'echec', 'ignore', 'plafonne',
                      'regroupe', 'annule', 'retenu'));
