-- 7336 — Socle 39 (stages), lot ST8 : « paquet 3e » : rapport de stage déposé par l'élève, avis de l'établissement,
-- oral planifié, relances aux familles sans stage (STG-289, STG-313). Additive, rejouable, sans JSON.

CREATE TABLE IF NOT EXISTS ent_stage_rapport (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    stage_id UUID NOT NULL,
    cle_objet TEXT NOT NULL CHECK (length(cle_objet) <= 300),
    nom_fichier TEXT NOT NULL CHECK (length(btrim(nom_fichier)) BETWEEN 1 AND 200),
    depose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    depose_par_personne_id UUID,
    avis TEXT CHECK (avis IS NULL OR avis IN ('satisfaisant', 'a_reprendre')),
    appreciation TEXT CHECK (appreciation IS NULL OR length(appreciation) <= 1000),
    avis_le TIMESTAMPTZ,
    avis_par_personne_id UUID,
    CONSTRAINT ent_stage_rapport_stage_uq UNIQUE (etablissement_id, stage_id),
    CONSTRAINT ent_stage_rapport_stage_fk FOREIGN KEY (etablissement_id, stage_id)
        REFERENCES ent_stage (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS ent_stage_oral (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    stage_id UUID NOT NULL,
    le DATE NOT NULL,
    heure_min SMALLINT NOT NULL CHECK (heure_min BETWEEN 0 AND 1439),
    lieu TEXT NOT NULL CHECK (length(btrim(lieu)) BETWEEN 1 AND 120),
    jury TEXT NOT NULL CHECK (length(jury) <= 300),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_par_personne_id UUID,
    CONSTRAINT ent_stage_oral_stage_uq UNIQUE (etablissement_id, stage_id),
    CONSTRAINT ent_stage_oral_stage_fk FOREIGN KEY (etablissement_id, stage_id)
        REFERENCES ent_stage (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS ent_stage_relance (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    periode_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par_personne_id UUID,
    CONSTRAINT ent_stage_relance_periode_fk FOREIGN KEY (etablissement_id, periode_id)
        REFERENCES ent_stage_periode (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_stage_relance_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_stage_relance_periode_idx
    ON ent_stage_relance (etablissement_id, periode_id, eleve_id, cree_le);

SELECT ent_rls_poser(ARRAY['ent_stage_rapport', 'ent_stage_oral', 'ent_stage_relance']);
