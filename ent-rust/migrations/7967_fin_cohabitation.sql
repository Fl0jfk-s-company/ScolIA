-- Socle 24, lot F14 : l'année de cohabitation avec Charlemagne. Exports conservés (pour dire ce qui a changé), factures
-- externes remises au seul payeur, écarts de payeur en file, soldes lus. Aucune écriture comptable. Additive, rejouable.

CREATE TABLE IF NOT EXISTS ent_fin_export_cohabitation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    type TEXT NOT NULL CHECK (type IN ('faits', 'payeurs')),
    periode DATE,
    contenu TEXT NOT NULL,
    lignes INT NOT NULL CHECK (lignes >= 0),
    genere_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    genere_par UUID NOT NULL
);
CREATE INDEX IF NOT EXISTS ent_fin_export_cohabitation_idx
    ON ent_fin_export_cohabitation (etablissement_id, type, periode, genere_le DESC);

CREATE TABLE IF NOT EXISTS ent_fin_depot_externe (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    personne_id UUID NOT NULL,
    document_id UUID NOT NULL,
    empreinte TEXT NOT NULL,
    depose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    depose_par UUID NOT NULL,
    CONSTRAINT ent_fin_depot_externe_uq UNIQUE (etablissement_id, personne_id, empreinte)
);

CREATE TABLE IF NOT EXISTS ent_fin_ecart_payeur (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID,
    fichier_nom TEXT NOT NULL CHECK (length(fichier_nom) <= 200),
    eleve_fourni TEXT NOT NULL CHECK (length(eleve_fourni) <= 200),
    payeur_fourni TEXT NOT NULL CHECK (length(payeur_fourni) <= 200),
    motif TEXT NOT NULL CHECK (length(motif) <= 300),
    empreinte TEXT NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par UUID NOT NULL,
    resolu_le TIMESTAMPTZ,
    resolu_par UUID,
    resolution TEXT CHECK (resolution IS NULL OR length(resolution) <= 300)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_fin_ecart_payeur_ouvert_uq
    ON ent_fin_ecart_payeur (etablissement_id, empreinte, payeur_fourni) WHERE resolu_le IS NULL;

CREATE TABLE IF NOT EXISTS ent_fin_solde_externe (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    personne_id UUID NOT NULL,
    au DATE NOT NULL,
    montant_centimes BIGINT NOT NULL,
    importe_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    importe_par UUID NOT NULL,
    PRIMARY KEY (etablissement_id, personne_id, au)
);

SELECT ent_rls_poser(ARRAY[
    'ent_fin_export_cohabitation',
    'ent_fin_depot_externe',
    'ent_fin_ecart_payeur',
    'ent_fin_solde_externe'
]);
