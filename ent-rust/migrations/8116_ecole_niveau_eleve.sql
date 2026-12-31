-- Socle 50 (premier degré), E50-4 — niveau de chaque élève d'une classe à plusieurs niveaux (ONDE : niveau et passage
-- de niveau, effectifs par niveau). Une ligne par élève et par année. Additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_ecole_eleve_niveau (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    niveau_id UUID NOT NULL,
    pose_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, annee_id, eleve_id),
    CONSTRAINT ent_ecole_eleve_niveau_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id),
    CONSTRAINT ent_ecole_eleve_niveau_niveau_fk FOREIGN KEY (etablissement_id, niveau_id)
        REFERENCES public.ent_niveau (etablissement_id, id) ON DELETE RESTRICT
);
SELECT public.ent_rls_poser(ARRAY['ent_ecole_eleve_niveau']);
