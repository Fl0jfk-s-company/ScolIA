-- Reprise des données d'un ancien logiciel par fichier tableur (socle 28, MS5 et MS11 ; reprises
-- d'historique des socles) : correspondance de colonnes réglable par établissement, essai à blanc,
-- reprise, annulation. Les lignes reprises forment un historique consultable, séparé des données
-- vivantes : elles ne déclenchent ni avis, ni relance, ni facturation, et s'annulent d'un bloc.
-- Migration additive et rejouable. Aucun JSON.

CREATE TABLE IF NOT EXISTS ent_repf_modele (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    domaine TEXT NOT NULL CHECK (length(domaine) BETWEEN 1 AND 40),
    source TEXT NOT NULL CHECK (source IN ('charlemagne', 'ecole_directe', 'pronote', 'application_actuelle', 'tableur')),
    modifie_par UUID REFERENCES ent_user (id) ON DELETE SET NULL,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repf_modele_uq UNIQUE (etablissement_id, domaine, source),
    CONSTRAINT ent_repf_modele_etab_id_uq UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS ent_repf_modele_colonne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    modele_id UUID NOT NULL,
    champ TEXT NOT NULL CHECK (length(champ) BETWEEN 1 AND 40),
    colonne TEXT NOT NULL CHECK (length(colonne) BETWEEN 1 AND 200),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repf_modele_colonne_uq UNIQUE (modele_id, champ),
    CONSTRAINT ent_repf_modele_colonne_fk FOREIGN KEY (etablissement_id, modele_id)
        REFERENCES ent_repf_modele (etablissement_id, id) ON DELETE CASCADE
);

-- Traduction des valeurs de l'ancien logiciel (« ABS NJ » devient « Absence »).
CREATE TABLE IF NOT EXISTS ent_repf_modele_valeur (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    modele_id UUID NOT NULL,
    champ TEXT NOT NULL CHECK (length(champ) BETWEEN 1 AND 40),
    valeur_source TEXT NOT NULL CHECK (length(valeur_source) BETWEEN 1 AND 200),
    valeur_cible TEXT NOT NULL CHECK (length(valeur_cible) BETWEEN 1 AND 200),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repf_modele_valeur_uq UNIQUE (modele_id, champ, valeur_source),
    CONSTRAINT ent_repf_modele_valeur_fk FOREIGN KEY (etablissement_id, modele_id)
        REFERENCES ent_repf_modele (etablissement_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS ent_repf_lot (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    domaine TEXT NOT NULL CHECK (length(domaine) BETWEEN 1 AND 40),
    source TEXT NOT NULL CHECK (source IN ('charlemagne', 'ecole_directe', 'pronote', 'application_actuelle', 'tableur')),
    nom_fichier TEXT NOT NULL CHECK (length(nom_fichier) BETWEEN 1 AND 200),
    statut TEXT NOT NULL DEFAULT 'essai' CHECK (statut IN ('essai', 'applique', 'annule')),
    nb_pretes INTEGER NOT NULL DEFAULT 0 CHECK (nb_pretes >= 0),
    nb_ecarts INTEGER NOT NULL DEFAULT 0 CHECK (nb_ecarts >= 0),
    nb_doublons INTEGER NOT NULL DEFAULT 0 CHECK (nb_doublons >= 0),
    cree_par UUID REFERENCES ent_user (id) ON DELETE SET NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    applique_par UUID REFERENCES ent_user (id) ON DELETE SET NULL,
    applique_le TIMESTAMPTZ,
    annule_par UUID REFERENCES ent_user (id) ON DELETE SET NULL,
    annule_le TIMESTAMPTZ,
    CONSTRAINT ent_repf_lot_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_repf_lot_annule_coherent CHECK (statut <> 'annule' OR annule_le IS NOT NULL),
    CONSTRAINT ent_repf_lot_applique_coherent CHECK (statut <> 'applique' OR applique_le IS NOT NULL)
);
CREATE INDEX IF NOT EXISTS ent_repf_lot_etab_idx ON ent_repf_lot (etablissement_id, cree_le DESC);

CREATE TABLE IF NOT EXISTS ent_repf_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lot_id UUID NOT NULL,
    numero INTEGER NOT NULL CHECK (numero >= 1),
    statut TEXT NOT NULL CHECK (statut IN ('prete', 'ecart', 'doublon')),
    motif TEXT CHECK (motif IS NULL OR length(motif) <= 500),
    eleve_id UUID,
    agent_id UUID,
    -- La personne telle que le fichier la désigne : sert à corriger un écart.
    personne_source TEXT CHECK (personne_source IS NULL OR length(personne_source) <= 300),
    date_debut DATE,
    date_fin DATE,
    annee TEXT CHECK (annee IS NULL OR length(annee) <= 20),
    periode TEXT CHECK (periode IS NULL OR length(periode) <= 60),
    libelle TEXT CHECK (libelle IS NULL OR length(libelle) <= 300),
    valeur TEXT CHECK (valeur IS NULL OR length(valeur) <= 300),
    detail TEXT CHECK (detail IS NULL OR length(detail) <= 2000),
    nombre NUMERIC(12, 2),
    -- Identité de la donnée : un même fait ne se reprend pas deux fois.
    empreinte TEXT CHECK (empreinte IS NULL OR length(empreinte) = 64),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repf_ligne_uq UNIQUE (lot_id, numero),
    CONSTRAINT ent_repf_ligne_lot_fk FOREIGN KEY (etablissement_id, lot_id)
        REFERENCES ent_repf_lot (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_repf_ligne_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES ent_eleve (etablissement_id, id),
    CONSTRAINT ent_repf_ligne_agent_fk FOREIGN KEY (etablissement_id, agent_id)
        REFERENCES ent_agent (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_repf_ligne_lot_idx ON ent_repf_ligne (etablissement_id, lot_id, statut);
CREATE INDEX IF NOT EXISTS ent_repf_ligne_eleve_idx ON ent_repf_ligne (etablissement_id, eleve_id)
    WHERE eleve_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS ent_repf_ligne_empreinte_idx ON ent_repf_ligne (etablissement_id, empreinte)
    WHERE empreinte IS NOT NULL;

SELECT ent_rls_poser(ARRAY[
    'ent_repf_modele', 'ent_repf_modele_colonne', 'ent_repf_modele_valeur', 'ent_repf_lot', 'ent_repf_ligne'
]);
