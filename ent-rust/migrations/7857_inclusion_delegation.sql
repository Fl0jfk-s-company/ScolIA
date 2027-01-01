-- Socle 35, IN9 (INC-304, R-INC35) : un titulaire de l'autorité parentale laisse une personne de confiance, déjà
-- rattachée à l'élève sans autorité parentale, lire les convocations et les mesures. Lecture seule, révocable.
CREATE TABLE IF NOT EXISTS public.ent_inc_delegation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    delegant_user_id UUID NOT NULL,
    delegue_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    revoquee_le TIMESTAMPTZ,
    revoquee_par UUID,
    CONSTRAINT ent_inc_delegation_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE CASCADE
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_inc_delegation_active_uq
    ON public.ent_inc_delegation (etablissement_id, eleve_id, delegue_user_id) WHERE revoquee_le IS NULL;
CREATE INDEX IF NOT EXISTS ent_inc_delegation_delegue_ix
    ON public.ent_inc_delegation (etablissement_id, delegue_user_id);

ALTER TABLE public.ent_inc_parametre ADD COLUMN IF NOT EXISTS delegation_lecture BOOLEAN NOT NULL DEFAULT true;

SELECT public.ent_rls_poser(ARRAY['ent_inc_delegation']);
