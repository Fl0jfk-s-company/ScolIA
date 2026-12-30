-- Socle 46, DEM3 : accord de chaque candidat (IVD-131) et étapes matérielles d'un scrutin consignées à son journal
-- (envoi du matériel IVD-141, dépôt des résultats IVD-159, remise des plis IVD-288).
ALTER TABLE public.ent_election_candidat
    ADD COLUMN IF NOT EXISTS accord_le TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS accord_mode TEXT;

ALTER TABLE public.ent_election_candidat DROP CONSTRAINT IF EXISTS ent_election_candidat_accord_chk;
ALTER TABLE public.ent_election_candidat ADD CONSTRAINT ent_election_candidat_accord_chk
    CHECK ((accord_le IS NULL) = (accord_mode IS NULL) AND (accord_mode IS NULL OR accord_mode IN ('papier', 'en_ligne')));

ALTER TABLE public.ent_election_journal DROP CONSTRAINT IF EXISTS ent_election_journal_nature_check;
ALTER TABLE public.ent_election_journal ADD CONSTRAINT ent_election_journal_nature_check
    CHECK (nature IN ('incident', 'report', 'rappel', 'materiel', 'depot', 'plis', 'remplacement'));
