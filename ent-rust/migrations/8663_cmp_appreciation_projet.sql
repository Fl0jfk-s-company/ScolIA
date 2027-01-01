-- Socle 22, CMP-145 : appréciation de l'élève dans un projet (EPI, AP, parcours), reprise au bilan périodique.
ALTER TABLE public.cmp_projet_eleve ADD COLUMN IF NOT EXISTS appreciation TEXT
    CHECK (appreciation IS NULL OR char_length(appreciation) <= 1000);
ALTER TABLE public.cmp_projet_eleve ADD COLUMN IF NOT EXISTS appreciation_par UUID;
ALTER TABLE public.cmp_projet_eleve ADD COLUMN IF NOT EXISTS appreciation_le TIMESTAMPTZ;
