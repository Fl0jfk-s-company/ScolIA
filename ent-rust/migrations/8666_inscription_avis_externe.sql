-- INS-54 : avis externe par lien à usage unique. Le jeton n'est jamais stocké (dérivé de l'identifiant).
CREATE TABLE IF NOT EXISTS ent_inscription_avis_externe (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    dossier_id UUID NOT NULL,
    organisme TEXT NOT NULL CHECK (char_length(organisme) BETWEEN 1 AND 200),
    email TEXT NOT NULL CHECK (char_length(email) <= 254),
    question TEXT NOT NULL CHECK (char_length(question) BETWEEN 3 AND 1000),
    expire_le TIMESTAMPTZ NOT NULL,
    repondu_le TIMESTAMPTZ,
    sens TEXT CHECK (sens IN ('favorable', 'reserve', 'defavorable', 'sans_avis')),
    texte TEXT CHECK (char_length(texte) <= 2000),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_inscription_avis_externe_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_inscription_avis_externe_dossier_fk
        FOREIGN KEY (etablissement_id, dossier_id)
        REFERENCES ent_inscription_dossier (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_inscription_avis_externe_dossier_idx
    ON ent_inscription_avis_externe (etablissement_id, dossier_id, cree_le);

SELECT ent_rls_poser(ARRAY['ent_inscription_avis_externe']);
