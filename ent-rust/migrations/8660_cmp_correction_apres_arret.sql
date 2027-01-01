-- Socle 22, CMP-131 : la direction corrige un positionnement d'une période arrêtée ; le motif reste sur la ligne, les
-- valeurs précédentes restent dans cmp_positionnement_historique (déclencheur existant).
ALTER TABLE public.cmp_positionnement
    ADD COLUMN IF NOT EXISTS correction_motif TEXT CHECK (correction_motif IS NULL OR char_length(correction_motif) BETWEEN 3 AND 300),
    ADD COLUMN IF NOT EXISTS correction_par UUID,
    ADD COLUMN IF NOT EXISTS correction_le TIMESTAMPTZ;
