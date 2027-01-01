-- Socle 22, CMP-114 : correspondance entre deux versions d'un référentiel (ancien élément vers nouvel élément).
CREATE TABLE IF NOT EXISTS public.cmp_correspondance (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    ancien_element_id UUID NOT NULL,
    nouveau_element_id UUID NOT NULL,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cmp_correspondance_uq UNIQUE (etablissement_id, ancien_element_id, nouveau_element_id),
    CONSTRAINT cmp_correspondance_ancien_fk FOREIGN KEY (etablissement_id, ancien_element_id)
        REFERENCES public.cmp_element (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT cmp_correspondance_nouveau_fk FOREIGN KEY (etablissement_id, nouveau_element_id)
        REFERENCES public.cmp_element (etablissement_id, id) ON DELETE CASCADE
);
SELECT ent_rls_poser(ARRAY['cmp_correspondance']);
