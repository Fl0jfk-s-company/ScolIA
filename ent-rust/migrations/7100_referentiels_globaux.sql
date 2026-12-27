-- Socle 9, lots X4 et X4 bis : référentiels globaux (COG communes et pays, base adresse nationale).
-- Comme `ref_calendrier_officiel` (333) : aucune colonne etablissement_id, donc aucune RLS ; chargement
-- par l'opérateur de la plateforme seulement (`ent-api referentiels …`), lecture par tout compte connecté.
-- Additive et rejouable.

CREATE TABLE IF NOT EXISTS ref_version (
    id UUID PRIMARY KEY,
    referentiel TEXT NOT NULL CHECK (referentiel IN ('cog_communes', 'cog_pays', 'calendrier', 'ban')),
    version TEXT NOT NULL CHECK (length(btrim(version)) BETWEEN 1 AND 64),
    source TEXT NOT NULL CHECK (length(btrim(source)) BETWEEN 1 AND 200),
    empreinte TEXT NOT NULL CHECK (length(empreinte) = 64),
    lignes INTEGER NOT NULL CHECK (lignes >= 0),
    charge_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS ref_version_dernier ON ref_version (referentiel, charge_le DESC);

CREATE TABLE IF NOT EXISTS ref_cog_commune (
    code TEXT NOT NULL CHECK (code ~ '^[0-9A-Z]{5}$'),
    libelle TEXT NOT NULL CHECK (length(libelle) BETWEEN 1 AND 160),
    libelle_norm TEXT NOT NULL,
    departement TEXT NOT NULL CHECK (length(departement) BETWEEN 2 AND 3),
    -- Commune disparue (fusion) : elle reste le lieu de naissance valable à la date de naissance.
    du DATE NOT NULL DEFAULT DATE '1943-01-01',
    au DATE,
    PRIMARY KEY (code, libelle, du)
);
CREATE INDEX IF NOT EXISTS ref_cog_commune_recherche ON ref_cog_commune (libelle_norm text_pattern_ops);

CREATE TABLE IF NOT EXISTS ref_cog_pays (
    code TEXT PRIMARY KEY CHECK (code ~ '^[0-9A-Z]{5}$'),
    libelle TEXT NOT NULL CHECK (length(libelle) BETWEEN 1 AND 160),
    libelle_norm TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS ref_cog_pays_recherche ON ref_cog_pays (libelle_norm text_pattern_ops);

CREATE TABLE IF NOT EXISTS ref_adresse_ban (
    code_insee TEXT NOT NULL CHECK (length(code_insee) = 5),
    code_postal TEXT NOT NULL CHECK (length(code_postal) = 5),
    commune TEXT NOT NULL,
    numero TEXT NOT NULL DEFAULT '',
    voie TEXT NOT NULL CHECK (length(voie) BETWEEN 1 AND 200),
    -- `voie_norm` : nom de voie puis commune, sans accents ni majuscules.
    voie_norm TEXT NOT NULL,
    PRIMARY KEY (code_insee, voie, numero, code_postal)
);
CREATE INDEX IF NOT EXISTS ref_adresse_ban_cp ON ref_adresse_ban (code_postal, voie_norm text_pattern_ops);
CREATE INDEX IF NOT EXISTS ref_adresse_ban_voie ON ref_adresse_ban (voie_norm text_pattern_ops);
