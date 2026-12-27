-- Socle 7, lot D16 : accès temporaire, en lecture et filigrané, à une **sélection** de documents (conseil, contrôle,
-- avocat, famille avant une instance). Jamais le dossier entier, jamais au-delà de 60 jours.

CREATE TABLE IF NOT EXISTS ent_doc_acces_temporaire (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    motif TEXT NOT NULL CHECK (motif IN ('instance', 'controle', 'famille_consultation', 'contentieux')),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 3 AND 200),
    jusqu_au TIMESTAMPTZ NOT NULL,
    clos_le TIMESTAMPTZ,
    ouvert_par UUID NOT NULL,
    ouvert_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_doc_acces_etab_id_uq UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS ent_doc_acces_beneficiaire (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    acces_id UUID NOT NULL,
    user_id UUID NOT NULL,
    PRIMARY KEY (etablissement_id, acces_id, user_id),
    CONSTRAINT ent_doc_acces_benef_cfk FOREIGN KEY (etablissement_id, acces_id)
        REFERENCES ent_doc_acces_temporaire (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_doc_acces_benef_user_idx ON ent_doc_acces_beneficiaire (etablissement_id, user_id);

CREATE TABLE IF NOT EXISTS ent_doc_acces_document (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    acces_id UUID NOT NULL,
    document_id UUID NOT NULL,
    PRIMARY KEY (etablissement_id, acces_id, document_id),
    CONSTRAINT ent_doc_acces_doc_cfk FOREIGN KEY (etablissement_id, acces_id)
        REFERENCES ent_doc_acces_temporaire (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_doc_acces_doc_document_cfk FOREIGN KEY (etablissement_id, document_id)
        REFERENCES ent_doc_document (etablissement_id, id) ON DELETE RESTRICT
);

SELECT ent_rls_poser(ARRAY[
    'ent_doc_acces_temporaire',
    'ent_doc_acces_beneficiaire',
    'ent_doc_acces_document'
]);
