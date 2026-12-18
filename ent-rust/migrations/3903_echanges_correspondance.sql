-- Socle 9, lot X2a — migration 3903 : correspondances confirmées et mémoire de la source.
-- Réf. : docs/socles/09_INTEROP.md §6.5, §6.6, §15.1.
--
-- ent_ech_correspondance : « cette clé source, c'est cette entité » (`meme`) ou « ce n'est pas elle » (`distinct`),
-- confirmée par un humain ; stable d'une année sur l'autre pour les élèves et les personnes, portant l'année pour
-- les entités annuelles (division, groupe, service). Dans l'établissement seulement (D-013).
-- ent_ech_valeur_source : l'EMPREINTE (HMAC-SHA-256 hexadécimal, clé dérivée par établissement, jamais la valeur) de la
-- dernière valeur reçue d'une source pour un champ. La conception disait `BYTEA` : D-036 l'interdit, d'où un texte
-- hexadécimal de 64 caractères, avec la version de clé et la version de normalisation (rotation sans mensonge).
-- Additive et rejouable ; aucune colonne semi-structurée, aucun tableau, aucun binaire.

CREATE TABLE IF NOT EXISTS ent_ech_correspondance (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    famille TEXT NOT NULL CHECK (famille ~ '^[a-z][a-z0-9_]{0,39}$'),
    type_entite TEXT NOT NULL CHECK (type_entite ~ '^[a-z][a-z0-9_]{0,59}$'),
    -- Identifiant dans la source : jamais un nom ni une adresse.
    cle_source TEXT NOT NULL CHECK (length(cle_source) BETWEEN 1 AND 200),
    -- Millésime pour une entité annuelle ; NULL pour une entité pérenne (élève, personne, agent).
    annee_millesime INT CHECK (annee_millesime IS NULL OR annee_millesime BETWEEN 2000 AND 2100),
    entite_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('meme', 'distinct')),
    confirme_par_user_id UUID NOT NULL,
    confirme_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    origine_lot_id UUID,
    CONSTRAINT ent_ech_correspondance_lot_cfk FOREIGN KEY (etablissement_id, origine_lot_id)
        REFERENCES ent_ech_lot (etablissement_id, id) ON DELETE RESTRICT
);
-- Une clé source ne désigne qu'une entité « même » ; un « distinct » ne se répète pas pour la même entité.
CREATE UNIQUE INDEX IF NOT EXISTS ent_ech_correspondance_meme_uq
    ON ent_ech_correspondance (etablissement_id, famille, type_entite, cle_source, COALESCE(annee_millesime, 0))
    WHERE nature = 'meme';
CREATE UNIQUE INDEX IF NOT EXISTS ent_ech_correspondance_distinct_uq
    ON ent_ech_correspondance (etablissement_id, famille, type_entite, cle_source, COALESCE(annee_millesime, 0), entite_id)
    WHERE nature = 'distinct';
CREATE INDEX IF NOT EXISTS ent_ech_correspondance_entite_idx
    ON ent_ech_correspondance (etablissement_id, type_entite, entite_id);

CREATE TABLE IF NOT EXISTS ent_ech_valeur_source (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    famille TEXT NOT NULL CHECK (famille ~ '^[a-z][a-z0-9_]{0,39}$'),
    type_entite TEXT NOT NULL CHECK (type_entite ~ '^[a-z][a-z0-9_]{0,59}$'),
    entite_id UUID NOT NULL,
    champ TEXT NOT NULL CHECK (champ ~ '^[a-z][a-z0-9_]{0,59}$'),
    -- HMAC-SHA-256 hexadécimal de la valeur normalisée (voir crate ent-echanges, module memoire_source).
    empreinte TEXT NOT NULL CHECK (empreinte ~ '^[0-9a-f]{64}$'),
    version_cle SMALLINT NOT NULL CHECK (version_cle >= 1),
    version_normalisation SMALLINT NOT NULL CHECK (version_normalisation >= 1),
    lot_id UUID NOT NULL,
    recu_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, famille, type_entite, entite_id, champ),
    CONSTRAINT ent_ech_valeur_source_lot_cfk FOREIGN KEY (etablissement_id, lot_id)
        REFERENCES ent_ech_lot (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_ech_valeur_source_lot_idx ON ent_ech_valeur_source (etablissement_id, lot_id);

SELECT ent_rls_poser(ARRAY[
    'ent_ech_correspondance',
    'ent_ech_valeur_source'
]);
