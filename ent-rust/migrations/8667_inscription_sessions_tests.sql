-- INS-53 : sessions de tests d'admission et leurs candidats. Les résultats sont des avis (ent_inscription_avis).
CREATE TABLE IF NOT EXISTS ent_inscription_session_test (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    libelle TEXT NOT NULL CHECK (char_length(libelle) BETWEEN 1 AND 200),
    debut TIMESTAMPTZ NOT NULL,
    lieu TEXT NOT NULL CHECK (char_length(lieu) BETWEEN 1 AND 200),
    surveillants TEXT CHECK (char_length(surveillants) <= 500),
    consignes TEXT CHECK (char_length(consignes) <= 2000),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_inscription_session_test_etab_id_uq UNIQUE (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_inscription_session_test_campagne_idx
    ON ent_inscription_session_test (etablissement_id, campagne_id, debut);

CREATE TABLE IF NOT EXISTS ent_inscription_session_candidat (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    session_id UUID NOT NULL,
    dossier_id UUID NOT NULL,
    convoque_le TIMESTAMPTZ,
    presence TEXT CHECK (presence IN ('present', 'absent')),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_inscription_session_candidat_uq UNIQUE (etablissement_id, session_id, dossier_id),
    CONSTRAINT ent_inscription_session_candidat_session_fk
        FOREIGN KEY (etablissement_id, session_id)
        REFERENCES ent_inscription_session_test (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_inscription_session_candidat_dossier_fk
        FOREIGN KEY (etablissement_id, dossier_id)
        REFERENCES ent_inscription_dossier (etablissement_id, id) ON DELETE CASCADE
);

SELECT ent_rls_poser(ARRAY['ent_inscription_session_test', 'ent_inscription_session_candidat']);
