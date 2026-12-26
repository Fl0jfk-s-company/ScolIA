-- 7325 — Socle 39, lot ST3 : jour « revenu au lycée » (STG-266, CSG-40). Ce jour-là, l'élève est attendu à l'appel.

CREATE TABLE IF NOT EXISTS public.ent_stage_jour_lycee (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    stage_id UUID NOT NULL,
    jour DATE NOT NULL,
    declare_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_jour_lycee_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_jour_lycee_uq UNIQUE (etablissement_id, stage_id, jour),
    CONSTRAINT ent_stage_jour_lycee_stage_fk FOREIGN KEY (etablissement_id, stage_id)
        REFERENCES public.ent_stage (etablissement_id, id) ON DELETE CASCADE
);

SELECT ent_rls_poser(ARRAY['ent_stage_jour_lycee']);
