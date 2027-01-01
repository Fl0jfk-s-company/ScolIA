-- Contrat de scolarisation d'un dossier d'admission (I7) : texte figé à la proposition, signature de la famille.
CREATE TABLE IF NOT EXISTS ent_inscription_contrat (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    dossier_id UUID NOT NULL,
    texte TEXT NOT NULL CHECK (length(texte) BETWEEN 1 AND 40000),
    empreinte TEXT NOT NULL CHECK (empreinte ~ '^[0-9a-f]{64}$'),
    propose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    propose_par UUID NOT NULL,
    remplace_le TIMESTAMPTZ,
    signe_le TIMESTAMPTZ,
    signataire_nom TEXT CHECK (signataire_nom IS NULL OR length(signataire_nom) <= 200),
    signataire_email TEXT,
    CONSTRAINT ent_inscription_contrat_signature_chk
        CHECK ((signe_le IS NULL) = (signataire_nom IS NULL) AND (signe_le IS NULL) = (signataire_email IS NULL)),
    CONSTRAINT ent_inscription_contrat_dossier_fk FOREIGN KEY (etablissement_id, dossier_id)
        REFERENCES ent_inscription_dossier (etablissement_id, id) ON DELETE CASCADE
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_inscription_contrat_courant_uq
    ON ent_inscription_contrat (etablissement_id, dossier_id) WHERE remplace_le IS NULL;
SELECT ent_rls_poser(ARRAY['ent_inscription_contrat']);
