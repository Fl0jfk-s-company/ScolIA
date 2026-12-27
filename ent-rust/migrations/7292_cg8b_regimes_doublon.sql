-- 7292 — Socle 48, lot CG8b (CGA-301, §33.1) : régime de chaque fonction comptable pendant l'année de doublon.
-- Un régime est une décision de la direction (jamais automatique), datée et motivée ; l'historique est conservé (ajout seul) et
-- le régime en vigueur d'une fonction est la décision la plus récente. Sans décision, la valeur par défaut du §33.1 s'applique.
-- Aucune donnée nominative. Additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_cg_regime_fonction (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fonction TEXT NOT NULL CHECK (fonction IN ('budget_achats', 'factures_paiements', 'facturation_familles', 'realise_produits', 'rapprochement_caisse')),
    regime TEXT NOT NULL CHECK (regime IN ('reel', 'parallele', 'hors_scolia')),
    motif TEXT NOT NULL CHECK (length(btrim(motif)) BETWEEN 3 AND 300),
    decide_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    decide_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS ent_cg_regime_fonction_idx ON public.ent_cg_regime_fonction (etablissement_id, fonction, decide_le DESC);
SELECT ent_rls_poser(ARRAY['ent_cg_regime_fonction']);

DO $$
DECLARE
    v_def TEXT;
    v_actions TEXT[];
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO v_def FROM pg_constraint c
     WHERE c.conrelid = 'public.ent_cg_geste'::regclass AND c.conname = 'ent_cg_geste_action_check';
    SELECT COALESCE(array_agg(DISTINCT m[1]), ARRAY[]::TEXT[]) INTO v_actions
      FROM regexp_matches(COALESCE(v_def, ''), '([a-z][a-z0-9]*_[a-z_0-9]+)', 'g') AS m;
    v_actions := v_actions || ARRAY['regime_fonction_decide'];
    ALTER TABLE public.ent_cg_geste DROP CONSTRAINT IF EXISTS ent_cg_geste_action_check;
    EXECUTE format('ALTER TABLE public.ent_cg_geste ADD CONSTRAINT ent_cg_geste_action_check CHECK (action = ANY (%L::text[]))',
                   (SELECT array_agg(DISTINCT a) FROM unnest(v_actions) AS a));
END
$$;
