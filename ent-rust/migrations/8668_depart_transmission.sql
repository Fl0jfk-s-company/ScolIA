-- INS-74 : transmissions de dossier scolaire (bordereau conservé). Le jeton du lien n'est jamais stocké.
CREATE TABLE IF NOT EXISTS ent_depart_transmission (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    depart_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    destinataire TEXT NOT NULL CHECK (char_length(destinataire) BETWEEN 1 AND 200),
    email TEXT CHECK (char_length(email) <= 254),
    mode TEXT NOT NULL CHECK (mode IN ('lien', 'papier')),
    documents UUID[] NOT NULL,
    titres TEXT[] NOT NULL,
    expire_le TIMESTAMPTZ,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    consultee_le TIMESTAMPTZ,
    CONSTRAINT ent_depart_transmission_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_depart_transmission_depart_fk
        FOREIGN KEY (etablissement_id, depart_id) REFERENCES ent_depart (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_depart_transmission_depart_idx
    ON ent_depart_transmission (etablissement_id, depart_id, cree_le);

SELECT ent_rls_poser(ARRAY['ent_depart_transmission']);
