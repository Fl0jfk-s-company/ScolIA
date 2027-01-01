-- Socle 43, PS9 : le texte d’engagement accepté est figé sur l’inscription (la direction peut ensuite modifier l’offre).
ALTER TABLE public.ent_part_inscription ADD COLUMN IF NOT EXISTS engagement_texte TEXT NOT NULL DEFAULT '';
