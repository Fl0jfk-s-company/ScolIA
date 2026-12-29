-- Socle 51, PBA4 — R-PBA29 : la note de colle alimente une évaluation du socle 21. Le lien est posé par la coordination,
-- par colloscope et par matière ; la note reportée est la moyenne des notes de colle en cours de l'élève. Additive.
CREATE TABLE IF NOT EXISTS public.ent_cpge_colle_evaluation (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    colloscope_id UUID NOT NULL,
    matiere_id UUID NOT NULL,
    evaluation_id UUID NOT NULL,
    lie_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, colloscope_id, matiere_id),
    CONSTRAINT ent_cpge_colle_evaluation_colloscope_fk FOREIGN KEY (etablissement_id, colloscope_id)
        REFERENCES public.ent_cpge_colloscope (etablissement_id, id) ON DELETE RESTRICT
);
SELECT public.ent_rls_poser(ARRAY['ent_cpge_colle_evaluation']);
