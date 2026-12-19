-- 2341 — Socle 17, lot AN0 : retrait d'une campagne déjà lancée (PD-08).
-- Un statut « retiree » et la trace du retrait (qui, quand, pourquoi). Additive, sans table nouvelle.
-- Règle 38 : en fin de tableau MIGRATIONS.

ALTER TABLE public.ent_campagne
    ADD COLUMN IF NOT EXISTS retiree_par UUID,
    ADD COLUMN IF NOT EXISTS retiree_le TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS retiree_motif TEXT;

ALTER TABLE public.ent_campagne DROP CONSTRAINT IF EXISTS ent_campagne_statut_chk;
ALTER TABLE public.ent_campagne
    ADD CONSTRAINT ent_campagne_statut_chk
    CHECK (statut IN ('brouillon', 'apercu', 'lancee', 'annulee', 'retiree'));
