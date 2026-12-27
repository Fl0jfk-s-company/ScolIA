-- 7012 — Socle 45 (CDI), lot BIB11 : projets (presse, prix littéraire, exposition…) et élèves inscrits
-- (`45_CDI.md` §15, CDI-230, 231). Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_cdi_projet (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    titre             TEXT NOT NULL,
    nature            TEXT NOT NULL,
    description       TEXT NOT NULL DEFAULT '',
    debut             DATE,
    fin               DATE,
    clos_le           TIMESTAMPTZ,
    cree_par          UUID NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cdi_projet_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cdi_projet_titre_chk CHECK (char_length(btrim(titre)) BETWEEN 1 AND 200),
    CONSTRAINT ent_cdi_projet_desc_chk CHECK (char_length(description) <= 1000),
    CONSTRAINT ent_cdi_projet_nature_chk CHECK (nature IN ('presse', 'prix_litteraire', 'concours', 'exposition', 'autre')),
    CONSTRAINT ent_cdi_projet_dates_chk CHECK (debut IS NULL OR fin IS NULL OR fin >= debut)
);

CREATE TABLE IF NOT EXISTS public.ent_cdi_projet_inscrit (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    projet_id         UUID NOT NULL,
    eleve_id          UUID NOT NULL,
    inscrit_par       UUID NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_le         TIMESTAMPTZ,
    CONSTRAINT ent_cdi_projet_inscrit_projet_fkey FOREIGN KEY (etablissement_id, projet_id)
        REFERENCES public.ent_cdi_projet (etablissement_id, id),
    CONSTRAINT ent_cdi_projet_inscrit_eleve_fkey FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_cdi_projet_inscrit_uniq ON public.ent_cdi_projet_inscrit (etablissement_id, projet_id, eleve_id)
    WHERE retire_le IS NULL;

SELECT ent_rls_poser(ARRAY['ent_cdi_projet', 'ent_cdi_projet_inscrit']);
