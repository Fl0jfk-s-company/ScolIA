-- 2452 — Socle 22, lot C7b : éléments adaptés d'un dispositif (`22_COMPETENCES.md` §12.3 ; CMP-110, CMP-136, CMP-258).
-- Un élément ADAPTÉ (`cmp_element.adapte`) est créé par le coordonnateur d'un dispositif (ULIS, SEGPA, UPE2A) et rattaché à
-- un élément ORDINAIRE de la même version : même composante du socle, même parent, mêmes niveaux. Le lien est une table à
-- part, copiée avec l'élément dans la version suivante. Additive et rejouable ; RLS posée ; aucune colonne JSON.

CREATE TABLE IF NOT EXISTS public.cmp_element_adapte_de (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    element_id UUID NOT NULL,
    ordinaire_element_id UUID NOT NULL,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, element_id),
    CONSTRAINT cmp_element_adapte_de_distinct_chk CHECK (element_id <> ordinaire_element_id),
    CONSTRAINT cmp_element_adapte_de_element_fk FOREIGN KEY (etablissement_id, element_id)
        REFERENCES public.cmp_element (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT cmp_element_adapte_de_ordinaire_fk FOREIGN KEY (etablissement_id, ordinaire_element_id)
        REFERENCES public.cmp_element (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS cmp_element_adapte_de_ordinaire_idx ON public.cmp_element_adapte_de (etablissement_id, ordinaire_element_id);

SELECT ent_rls_poser(ARRAY['cmp_element_adapte_de']);
