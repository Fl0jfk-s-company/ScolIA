-- 8693 — Socles 42 et 48 (VOY-232, lot V13) : factures fournisseurs rattachées à une sortie. Une facture n'est rattachée qu'à une
-- sortie ; le rattachement se corrige (retrait) tant que la sortie n'est pas close et que la charge n'est pas imputée.
-- Additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_sortie_facture (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sortie_id UUID NOT NULL,
    facture_id UUID NOT NULL,
    rattache_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sortie_facture_uq UNIQUE (etablissement_id, facture_id),
    CONSTRAINT ent_sortie_facture_sortie_fk FOREIGN KEY (etablissement_id, sortie_id)
        REFERENCES public.ent_sortie (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_sortie_facture_facture_fk FOREIGN KEY (etablissement_id, facture_id)
        REFERENCES public.ent_cg_facture_fournisseur (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_sortie_facture_sortie_idx ON public.ent_sortie_facture (etablissement_id, sortie_id);
SELECT ent_rls_poser(ARRAY['ent_sortie_facture']);
