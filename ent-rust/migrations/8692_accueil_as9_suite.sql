-- Socle 14, AS9 (suite) : plans en fichiers, versions datées du référentiel PPMS et accusés de lecture.

CREATE TABLE IF NOT EXISTS ent_accueil_ppms_fichier (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    element_id       UUID NOT NULL REFERENCES ent_accueil_ppms (id) ON DELETE CASCADE,
    nom              TEXT NOT NULL CHECK (char_length(btrim(nom)) BETWEEN 1 AND 120),
    mime             TEXT NOT NULL,
    taille           INTEGER NOT NULL,
    object_key       TEXT NOT NULL,
    ajoute_par       UUID NOT NULL REFERENCES ent_user (id),
    ajoute_le        TIMESTAMPTZ NOT NULL
);
CREATE INDEX IF NOT EXISTS ent_accueil_ppms_fichier_idx ON ent_accueil_ppms_fichier (etablissement_id, element_id);

CREATE TABLE IF NOT EXISTS ent_accueil_ppms_publication (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    numero           INTEGER NOT NULL,
    note             TEXT NOT NULL CHECK (char_length(note) <= 500),
    publiee_par      UUID NOT NULL REFERENCES ent_user (id),
    publiee_le       TIMESTAMPTZ NOT NULL,
    UNIQUE (etablissement_id, numero)
);

CREATE TABLE IF NOT EXISTS ent_accueil_ppms_lecture (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    publication_id   UUID NOT NULL REFERENCES ent_accueil_ppms_publication (id),
    user_id          UUID NOT NULL REFERENCES ent_user (id),
    lu_le            TIMESTAMPTZ NOT NULL,
    UNIQUE (etablissement_id, publication_id, user_id)
);

SELECT ent_rls_poser(ARRAY['ent_accueil_ppms_fichier', 'ent_accueil_ppms_publication', 'ent_accueil_ppms_lecture']);
