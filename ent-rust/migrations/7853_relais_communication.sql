-- Socle 4, ADM-85 (R-A6) : relais de communication d'une famille (interprète familial, médiateur). Une information pour
-- « appeler la famille » : aucun compte, aucun droit sur la scolarité.
CREATE TABLE IF NOT EXISTS public.ent_eleve_relais (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    nom TEXT NOT NULL CHECK (length(btrim(nom)) BETWEEN 2 AND 120),
    telephone TEXT CHECK (length(telephone) <= 30),
    langue TEXT CHECK (length(langue) <= 60),
    mineur BOOLEAN NOT NULL DEFAULT false,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_le TIMESTAMPTZ,
    CONSTRAINT ent_eleve_relais_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_eleve_relais_eleve_idx ON public.ent_eleve_relais (etablissement_id, eleve_id);
SELECT public.ent_rls_poser(ARRAY['ent_eleve_relais']);
