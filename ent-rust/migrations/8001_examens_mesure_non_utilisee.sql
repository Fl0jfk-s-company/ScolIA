-- Socle 38, EX5 : une mesure appliquée que le candidat n'a pas utilisée (tiers-temps décliné, ordinateur non pris). À part de
-- l'application, qui se recalcule ; aucun motif n'est recueilli (R-EX11).
CREATE TABLE IF NOT EXISTS public.ent_exa_mesure_non_utilisee (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    candidat_id UUID NOT NULL,
    mesure_ref_id UUID NOT NULL,
    signale_par UUID NOT NULL,
    signale_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, candidat_id, mesure_ref_id)
);
SELECT ent_rls_poser(ARRAY['ent_exa_mesure_non_utilisee']);
