-- PI2 (IND-154, IND-155) : abonnement personnel au résumé hebdomadaire de son tableau de pilotage.
CREATE TABLE IF NOT EXISTS public.pil_abonnement_resume (
    etablissement_id UUID NOT NULL,
    user_id          UUID NOT NULL,
    actif            BOOLEAN NOT NULL DEFAULT true,
    modifie_le       TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, user_id)
);
SELECT ent_rls_poser(ARRAY['pil_abonnement_resume']);
