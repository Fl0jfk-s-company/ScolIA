-- 7004 — Socle 45 (CDI), lot BIB6 : une fermeture ou une présence saisie par erreur s'annule.
-- La fermeture reste en historique (annulée) ; les venues qu'elle avait retirées redeviennent « attendues ».
-- Additive et rejouable.

ALTER TABLE public.ent_cdi_fermeture ADD COLUMN IF NOT EXISTS annulee_le TIMESTAMPTZ;
ALTER TABLE public.ent_cdi_fermeture ADD COLUMN IF NOT EXISTS annulee_par UUID;
ALTER TABLE public.ent_cdi_venue ADD COLUMN IF NOT EXISTS fermeture_id UUID;
