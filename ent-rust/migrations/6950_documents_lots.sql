-- Socle 7, lot D7 : envois par lot (certificats et attestations d'une classe ou d'un niveau), programmables et repris après
-- coupure. Un élément = un élève ; son document n'est émis qu'une fois.

CREATE TABLE IF NOT EXISTS ent_doc_lot (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    nature_code TEXT NOT NULL
        CHECK (nature_code ~ '^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)+$' AND length(nature_code) <= 80),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 200),
    programme_le TIMESTAMPTZ,
    etat TEXT NOT NULL DEFAULT 'valide'
        CHECK (etat IN ('valide', 'en_cours', 'termine', 'annule')),
    cree_par UUID NOT NULL,
    cree_role TEXT NOT NULL CHECK (length(cree_role) BETWEEN 1 AND 80),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    termine_le TIMESTAMPTZ,
    CONSTRAINT ent_doc_lot_etab_id_uq UNIQUE (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_doc_lot_a_traiter_idx ON ent_doc_lot (etablissement_id, etat, programme_le);

CREATE TABLE IF NOT EXISTS ent_doc_lot_element (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lot_id UUID NOT NULL,
    rang INTEGER NOT NULL CHECK (rang >= 0),
    eleve_id UUID NOT NULL,
    classe TEXT,
    -- Nul tant que l'élément n'est ni émis ni écarté.
    document_id UUID,
    ecarte_motif TEXT CHECK (ecarte_motif IS NULL OR length(ecarte_motif) BETWEEN 1 AND 500),
    pris_le TIMESTAMPTZ,
    PRIMARY KEY (etablissement_id, lot_id, rang),
    CONSTRAINT ent_doc_lot_element_lot_cfk FOREIGN KEY (etablissement_id, lot_id)
        REFERENCES ent_doc_lot (etablissement_id, id) ON DELETE CASCADE
);

SELECT ent_rls_poser(ARRAY[
    'ent_doc_lot',
    'ent_doc_lot_element'
]);
