-- 7233 — Socle 40, lot R9 : pesées des restes, registre des dons, parts EGalim de l'année. Aucune donnée d'élève.

CREATE TABLE IF NOT EXISTS public.ent_repas_pesee (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    activite_id       UUID NOT NULL,
    jour              DATE NOT NULL,
    nature            TEXT NOT NULL,
    grammes           INTEGER NOT NULL,
    saisi_par         UUID,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    annule_le         TIMESTAMPTZ,
    annule_par        UUID,
    CONSTRAINT ent_repas_pesee_nature_chk CHECK (nature IN ('assiettes', 'prepare_non_servi', 'pain', 'autre')),
    CONSTRAINT ent_repas_pesee_grammes_chk CHECK (grammes BETWEEN 1 AND 1000000),
    CONSTRAINT ent_repas_pesee_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_repas_pesee_activite_fkey
        FOREIGN KEY (etablissement_id, activite_id) REFERENCES public.ent_repas_activite (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_repas_pesee_jour_idx ON public.ent_repas_pesee (etablissement_id, jour);

CREATE TABLE IF NOT EXISTS public.ent_repas_don (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    jour              DATE NOT NULL,
    association       TEXT NOT NULL,
    grammes           INTEGER NOT NULL,
    saisi_par         UUID,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repas_don_association_chk CHECK (char_length(btrim(association)) BETWEEN 1 AND 200),
    CONSTRAINT ent_repas_don_grammes_chk CHECK (grammes BETWEEN 1 AND 1000000),
    CONSTRAINT ent_repas_don_etab_id_uniq UNIQUE (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_repas_don_jour_idx ON public.ent_repas_don (etablissement_id, jour);

CREATE TABLE IF NOT EXISTS public.ent_repas_egalim (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    annee             SMALLINT NOT NULL,
    durable_dixiemes  INTEGER NOT NULL,
    bio_dixiemes      INTEGER NOT NULL,
    source            TEXT NOT NULL,
    saisi_par         UUID,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repas_egalim_annee_chk CHECK (annee BETWEEN 2020 AND 2100),
    CONSTRAINT ent_repas_egalim_parts_chk CHECK (
        durable_dixiemes BETWEEN 0 AND 1000 AND bio_dixiemes BETWEEN 0 AND durable_dixiemes),
    CONSTRAINT ent_repas_egalim_source_chk CHECK (source IN ('achats', 'teledeclaration')),
    CONSTRAINT ent_repas_egalim_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_repas_egalim_annee_uniq UNIQUE (etablissement_id, annee)
);

SELECT ent_rls_poser(ARRAY['ent_repas_pesee', 'ent_repas_don', 'ent_repas_egalim']);
