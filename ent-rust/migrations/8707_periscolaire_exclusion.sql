-- Socle 43, lot PS1 (PSC-136) : exclusion motivée d'une activité. La décision écrite est portée par l'inscription.
ALTER TABLE public.ent_per_inscription ADD COLUMN IF NOT EXISTS exclusion_decision TEXT
    CHECK (exclusion_decision IS NULL OR char_length(btrim(exclusion_decision)) BETWEEN 10 AND 500);
ALTER TABLE public.ent_per_inscription DROP CONSTRAINT IF EXISTS ent_per_inscription_retire_motif_check;
ALTER TABLE public.ent_per_inscription ADD CONSTRAINT ent_per_inscription_retire_motif_check
    CHECK (retire_motif IS NULL OR retire_motif IN ('famille', 'eleve', 'etablissement', 'fin_activite', 'autre', 'exclusion'));
