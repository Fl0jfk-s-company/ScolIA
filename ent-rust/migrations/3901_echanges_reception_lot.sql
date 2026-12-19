-- Socle 9, lot X1b — migration 3901 : réception des fichiers, lots, étapes.
-- Réf. : docs/socles/09_INTEROP.md §6.1, §6.3, §15.1.
--
-- Une réception = un fichier brut déposé (empreinte SHA-256, analyse du socle 7, quarantaine). Un lot = une lecture
-- d'une réception par un connecteur ; il suit la chaîne des étapes (§6.1) et ne porte QUE des compteurs et des
-- métadonnées : jamais de valeur personnelle (la `synthese JSONB` de la conception devient des compteurs typés, D-036).
-- Le fichier lui-même vit dans le socle 7 (`document_id`, référence sans clé étrangère : le socle 7 et ses purges
-- restent maîtres de l'objet).

CREATE TABLE IF NOT EXISTS ent_ech_reception (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    document_id UUID,
    empreinte_sha256 TEXT NOT NULL CHECK (empreinte_sha256 ~ '^[0-9a-f]{64}$'),
    taille BIGINT NOT NULL CHECK (taille >= 0),
    type_reel TEXT CHECK (type_reel IS NULL OR length(type_reel) <= 120),
    nom_fichier TEXT NOT NULL CHECK (length(nom_fichier) BETWEEN 1 AND 255),
    canal TEXT NOT NULL CHECK (canal IN ('depot', 'sftp', 'webservice', 'reception_centrale')),
    recu_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    recu_par_user_id UUID,
    analyse_statut TEXT NOT NULL DEFAULT 'en_cours' CHECK (analyse_statut IN ('en_cours', 'saine', 'quarantaine')),
    motif_quarantaine TEXT CHECK (motif_quarantaine IS NULL OR length(motif_quarantaine) <= 300),
    CONSTRAINT ent_ech_reception_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ech_reception_quarantaine_chk CHECK ((analyse_statut = 'quarantaine') = (motif_quarantaine IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS ent_ech_reception_empreinte_idx ON ent_ech_reception (etablissement_id, empreinte_sha256);

CREATE TABLE IF NOT EXISTS ent_ech_lot (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    reception_id UUID NOT NULL,
    connecteur TEXT NOT NULL CHECK (connecteur ~ '^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)*$' AND length(connecteur) <= 80),
    version_format TEXT CHECK (version_format IS NULL OR length(version_format) BETWEEN 1 AND 40),
    sens TEXT NOT NULL CHECK (sens IN ('entrant', 'retour')),
    uai_fichier TEXT CHECK (uai_fichier IS NULL OR uai_fichier ~ '^[0-9]{7}[A-Z]$'),
    annee_millesime INT CHECK (annee_millesime IS NULL OR annee_millesime BETWEEN 2000 AND 2100),
    date_extraction DATE,
    statut TEXT NOT NULL DEFAULT 'recu' CHECK (statut IN (
        'recu', 'identifie', 'refuse', 'lu', 'analyse', 'previsualise', 'bloque_volume', 'en_application',
        'applique', 'applique_partiellement', 'abandonne', 'annule', 'annule_partiellement', 'clos', 'expire')),
    -- Compteurs de la synthèse (jamais de valeur).
    nb_enregistrements INT NOT NULL DEFAULT 0 CHECK (nb_enregistrements >= 0),
    nb_rejets INT NOT NULL DEFAULT 0 CHECK (nb_rejets >= 0),
    garde_fou_leve_par_user_id UUID,
    garde_fou_motif TEXT CHECK (garde_fou_motif IS NULL OR length(garde_fou_motif) BETWEEN 1 AND 500),
    applique_par_user_id UUID,
    applique_le TIMESTAMPTZ,
    annule_par_user_id UUID,
    annule_le TIMESTAMPTZ,
    -- Pour un compte rendu : l'export dont il rend compte (table 3905, sans clé étrangère ici).
    parent_export_id UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    expire_le TIMESTAMPTZ,
    CONSTRAINT ent_ech_lot_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ech_lot_reception_cfk FOREIGN KEY (etablissement_id, reception_id)
        REFERENCES ent_ech_reception (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ech_lot_applique_chk CHECK ((applique_le IS NULL) = (applique_par_user_id IS NULL)),
    CONSTRAINT ent_ech_lot_annule_chk CHECK ((annule_le IS NULL) = (annule_par_user_id IS NULL)),
    -- Un garde-fou levé dit qui et pourquoi.
    CONSTRAINT ent_ech_lot_garde_chk CHECK ((garde_fou_leve_par_user_id IS NULL) = (garde_fou_motif IS NULL))
);
CREATE INDEX IF NOT EXISTS ent_ech_lot_connecteur_idx ON ent_ech_lot (etablissement_id, connecteur, cree_le DESC);
CREATE INDEX IF NOT EXISTS ent_ech_lot_reception_idx ON ent_ech_lot (etablissement_id, reception_id);

CREATE TABLE IF NOT EXISTS ent_ech_lot_etape (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lot_id UUID NOT NULL,
    etape TEXT NOT NULL CHECK (etape IN (
        'reception', 'identification', 'lecture', 'normalisation', 'rapprochement', 'differences',
        'garde_fou_volume', 'application', 'rapport', 'annulation')),
    debut TIMESTAMPTZ NOT NULL DEFAULT now(),
    fin TIMESTAMPTZ,
    resultat TEXT CHECK (resultat IS NULL OR resultat IN ('ok', 'refuse', 'erreur')),
    -- Code du motif (catalogue), jamais une valeur personnelle.
    code TEXT CHECK (code IS NULL OR code ~ '^[a-z0-9_]{1,60}$'),
    CONSTRAINT ent_ech_lot_etape_lot_cfk FOREIGN KEY (etablissement_id, lot_id)
        REFERENCES ent_ech_lot (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ech_lot_etape_fin_chk CHECK ((fin IS NULL) = (resultat IS NULL) AND (fin IS NULL OR fin >= debut))
);
CREATE INDEX IF NOT EXISTS ent_ech_lot_etape_lot_idx ON ent_ech_lot_etape (etablissement_id, lot_id, debut);

SELECT ent_rls_poser(ARRAY[
    'ent_ech_reception',
    'ent_ech_lot',
    'ent_ech_lot_etape'
]);
