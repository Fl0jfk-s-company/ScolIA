-- Enseignements transversaux (éducation à la vie affective, relationnelle et à la sexualité, et autres domaines) :
-- programme par niveau, responsables, positionnement des intervenants classe par classe, validation.
CREATE TABLE IF NOT EXISTS ent_trv_domaine (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120),
    description TEXT NOT NULL DEFAULT '' CHECK (char_length(description) <= 600),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_le TIMESTAMPTZ,
    CONSTRAINT ent_trv_domaine_uq UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS ent_trv_responsable (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    domaine_id UUID NOT NULL,
    user_id UUID NOT NULL REFERENCES ent_user (id) ON DELETE CASCADE,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, domaine_id, user_id),
    CONSTRAINT ent_trv_responsable_domaine_fk FOREIGN KEY (etablissement_id, domaine_id)
        REFERENCES ent_trv_domaine (etablissement_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS ent_trv_seance (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    domaine_id UUID NOT NULL,
    niveau TEXT NOT NULL CHECK (niveau IN ('6e', '5e', '4e', '3e', '2nde', '1ere', 'tle')),
    numero SMALLINT NOT NULL CHECK (numero BETWEEN 1 AND 20),
    theme TEXT NOT NULL CHECK (char_length(btrim(theme)) BETWEEN 1 AND 200),
    intervenant TEXT NOT NULL DEFAULT '' CHECK (char_length(intervenant) <= 120),
    -- Qui peut se positionner seul ; un responsable peut toujours positionner quelqu'un.
    qui TEXT NOT NULL CHECK (qui IN ('libre', 'discipline', 'sante', 'association')),
    discipline TEXT CHECK (discipline IS NULL OR char_length(btrim(discipline)) BETWEEN 1 AND 60),
    mixte BOOLEAN NOT NULL DEFAULT true,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_le TIMESTAMPTZ,
    CONSTRAINT ent_trv_seance_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_trv_seance_discipline_chk CHECK ((qui = 'discipline') = (discipline IS NOT NULL)),
    CONSTRAINT ent_trv_seance_domaine_fk FOREIGN KEY (etablissement_id, domaine_id)
        REFERENCES ent_trv_domaine (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_trv_seance_numero_uq
    ON ent_trv_seance (etablissement_id, domaine_id, niveau, numero) WHERE retire_le IS NULL;

CREATE TABLE IF NOT EXISTS ent_trv_positionnement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    seance_id UUID NOT NULL,
    classe_id UUID NOT NULL REFERENCES ent_classe (id) ON DELETE CASCADE,
    user_id UUID NOT NULL REFERENCES ent_user (id),
    idee TEXT NOT NULL DEFAULT '' CHECK (char_length(idee) <= 2000),
    date_seance DATE,
    etat TEXT NOT NULL CHECK (etat IN ('en_attente', 'valide', 'a_modifier', 'refuse', 'retire')),
    commentaire TEXT NOT NULL DEFAULT '' CHECK (char_length(commentaire) <= 600),
    decide_par UUID,
    decide_le TIMESTAMPTZ,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_trv_positionnement_seance_fk FOREIGN KEY (etablissement_id, seance_id)
        REFERENCES ent_trv_seance (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_trv_positionnement_actif_uq
    ON ent_trv_positionnement (etablissement_id, seance_id, classe_id, user_id) WHERE etat NOT IN ('refuse', 'retire');

SELECT ent_rls_poser(ARRAY['ent_trv_domaine', 'ent_trv_responsable', 'ent_trv_seance', 'ent_trv_positionnement']);
