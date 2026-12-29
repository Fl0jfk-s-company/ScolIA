-- 7923 — Socle 30 (CH6) : une étape de plan porte la carte (brouillon) préparée pour elle. L'avancement du plan se lit sur
-- l'état réel de cette carte (confirmée, abandonnée, échouée, expirée) : l'étape suivante ne se prépare qu'après l'exécution
-- de la précédente (R-CH17). Additive.
ALTER TABLE public.ent_ia_plan_etape ADD COLUMN IF NOT EXISTS brouillon_id UUID;
CREATE UNIQUE INDEX IF NOT EXISTS ent_ia_plan_etape_brouillon_uniq
    ON public.ent_ia_plan_etape (etablissement_id, brouillon_id) WHERE brouillon_id IS NOT NULL;
