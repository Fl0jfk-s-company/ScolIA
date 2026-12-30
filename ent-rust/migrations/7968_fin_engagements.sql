-- Socle 24, lot F4 : le débiteur du contrat (signataires et clause de solidarité, R-F29) et l'échantillon relu avant un
-- lot de plus de 20 pièces (FAC-158). Additive et rejouable.

CREATE TABLE IF NOT EXISTS ent_fin_engagement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    annee_scolaire TEXT NOT NULL CHECK (annee_scolaire ~ '^[0-9]{4}-[0-9]{4}$'),
    clause TEXT NOT NULL DEFAULT 'a_verifier' CHECK (clause IN ('solidaire', 'non_solidaire', 'a_verifier')),
    document_id UUID,
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    maj_par UUID NOT NULL,
    CONSTRAINT ent_fin_engagement_uq UNIQUE (etablissement_id, eleve_id, annee_scolaire)
);

CREATE TABLE IF NOT EXISTS ent_fin_engagement_signataire (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    engagement_id UUID NOT NULL REFERENCES ent_fin_engagement (id) ON DELETE CASCADE,
    personne_id UUID NOT NULL,
    PRIMARY KEY (engagement_id, personne_id)
);

CREATE TABLE IF NOT EXISTS ent_fin_echantillon (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    empreinte TEXT NOT NULL,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, empreinte, cree_par)
);

SELECT ent_rls_poser(ARRAY[
    'ent_fin_engagement',
    'ent_fin_engagement_signataire',
    'ent_fin_echantillon'
]);
