-- 8353 — Socle 38, EXA-200 à 205 : campagne annuelle de demandes d'aménagement d'examen. Une ligne par élève visé, qui garde
-- la date d'information des responsables et la déclaration « demande déposée ». Aucune pièce médicale. Additive ; RLS.
CREATE TABLE IF NOT EXISTS public.ent_exa_campagne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    examen_code TEXT NOT NULL CHECK (examen_code ~ '^[a-z][a-z0-9_]{1,39}$'),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 160),
    date_limite DATE NOT NULL,
    consignes TEXT CHECK (consignes IS NULL OR char_length(btrim(consignes)) BETWEEN 1 AND 2000),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_campagne_uq UNIQUE (etablissement_id, id)
);
CREATE TABLE IF NOT EXISTS public.ent_exa_campagne_eleve (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    informe_le TIMESTAMPTZ,
    depose_le DATE,
    depose_par UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_campagne_eleve_uq UNIQUE (etablissement_id, campagne_id, eleve_id),
    CONSTRAINT ent_exa_campagne_eleve_depot_chk CHECK ((depose_le IS NULL) = (depose_par IS NULL)),
    CONSTRAINT ent_exa_campagne_eleve_campagne_fk FOREIGN KEY (etablissement_id, campagne_id)
        REFERENCES public.ent_exa_campagne (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_campagne_eleve_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
SELECT public.ent_rls_poser(ARRAY['ent_exa_campagne', 'ent_exa_campagne_eleve']);
