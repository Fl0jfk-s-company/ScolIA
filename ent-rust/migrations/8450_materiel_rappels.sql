-- 8450 — Socle 44 : rappels de retard des prêts de matériel (RSM-133, S-4407), réglables par établissement.
-- Additive et rejouable.
ALTER TABLE public.ent_materiel_reglage ADD COLUMN IF NOT EXISTS rappels_retard BOOLEAN NOT NULL DEFAULT true;
