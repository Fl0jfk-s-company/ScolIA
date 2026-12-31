-- Socle 38, EXA-250 : l'évaluation commune créée au 21 pour une épreuve interne. Une par épreuve.
CREATE TABLE IF NOT EXISTS public.ent_exa_epreuve_commune (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    epreuve_id UUID NOT NULL,
    commune_id UUID NOT NULL,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_epreuve_commune_uq UNIQUE (etablissement_id, epreuve_id),
    CONSTRAINT ent_exa_epreuve_commune_epreuve_fk FOREIGN KEY (etablissement_id, epreuve_id)
        REFERENCES public.ent_exa_epreuve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_epreuve_commune_eval_fk FOREIGN KEY (commune_id, etablissement_id)
        REFERENCES public.eva_evaluation_commune (id, etablissement_id) ON DELETE RESTRICT
);

SELECT public.ent_rls_poser(ARRAY['ent_exa_epreuve_commune']);
