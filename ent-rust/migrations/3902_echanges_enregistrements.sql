-- Socle 9, lot X1b — migration 3902 : enregistrements d'un lot et rejets.
-- Réf. : docs/socles/09_INTEROP.md §15.1.
--
-- L'enregistrement ne porte ni valeur ni fiche : seulement sa clé source, sa position (« ligne 214 », sans valeur),
-- son statut et l'entité retrouvée. La fiche canonique chiffrée de la conception (`donnees BYTEA`) est interdite par
-- D-036 : elle viendra avec le lot X2a, soit en objet du socle 7 référencé, soit en colonnes typées, sur décision du
-- pilote (question ouverte, voir docs/socles/09_INTEROP_X1B_LIVRAISON.md).

CREATE TABLE IF NOT EXISTS ent_ech_enregistrement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lot_id UUID NOT NULL,
    ordre INT NOT NULL CHECK (ordre >= 1),
    type_entite TEXT NOT NULL CHECK (type_entite ~ '^[a-z][a-z0-9_]{0,59}$'),
    -- Identifiant de l'enregistrement dans la source (ELEVE_ID, clé de ligne…) : jamais un nom ni une adresse.
    cle_source TEXT NOT NULL CHECK (length(cle_source) BETWEEN 1 AND 200),
    -- « ligne 214 » ou chemin XML, sans valeur.
    localisation TEXT CHECK (localisation IS NULL OR length(localisation) <= 200),
    statut TEXT NOT NULL DEFAULT 'a_rapprocher' CHECK (statut IN (
        'a_rapprocher', 'rapproche', 'nouveau', 'rejete', 'ignore', 'applique', 'refuse', 'annule')),
    entite_id UUID,
    paquet INT CHECK (paquet IS NULL OR paquet >= 1),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ech_enregistrement_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ech_enregistrement_ordre_uq UNIQUE (lot_id, ordre),
    CONSTRAINT ent_ech_enregistrement_lot_cfk FOREIGN KEY (etablissement_id, lot_id)
        REFERENCES ent_ech_lot (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_ech_enregistrement_cle_idx
    ON ent_ech_enregistrement (etablissement_id, type_entite, cle_source);

CREATE TABLE IF NOT EXISTS ent_ech_rejet (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lot_id UUID NOT NULL,
    enregistrement_id UUID,
    localisation TEXT CHECK (localisation IS NULL OR length(localisation) <= 200),
    -- Code du catalogue des rejets ; le libellé affiché est rédigé sans valeur personnelle.
    code TEXT NOT NULL CHECK (code ~ '^[a-z0-9_]{1,60}$'),
    libelle TEXT NOT NULL CHECK (length(libelle) BETWEEN 1 AND 300),
    gravite TEXT NOT NULL CHECK (gravite IN ('bloquant', 'avertissement')),
    traite TEXT NOT NULL DEFAULT 'non' CHECK (traite IN ('non', 'corrige', 'ignore')),
    traite_par_user_id UUID,
    traite_le TIMESTAMPTZ,
    motif TEXT CHECK (motif IS NULL OR length(motif) <= 500),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ech_rejet_lot_cfk FOREIGN KEY (etablissement_id, lot_id)
        REFERENCES ent_ech_lot (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ech_rejet_enregistrement_cfk FOREIGN KEY (etablissement_id, enregistrement_id)
        REFERENCES ent_ech_enregistrement (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ech_rejet_traite_chk CHECK ((traite = 'non') = (traite_le IS NULL) AND (traite_le IS NULL) = (traite_par_user_id IS NULL))
);
CREATE INDEX IF NOT EXISTS ent_ech_rejet_lot_idx ON ent_ech_rejet (etablissement_id, lot_id, traite);

SELECT ent_rls_poser(ARRAY[
    'ent_ech_enregistrement',
    'ent_ech_rejet'
]);
