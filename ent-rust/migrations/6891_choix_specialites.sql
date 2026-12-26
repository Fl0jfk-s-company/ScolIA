-- Découverte des spécialités : campagne, classes concernées, créneaux à places limitées, choix des élèves, validation.
CREATE TABLE IF NOT EXISTS ent_spe_campagne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    titre TEXT NOT NULL CHECK (char_length(btrim(titre)) BETWEEN 1 AND 160),
    description TEXT NOT NULL DEFAULT '' CHECK (char_length(description) <= 2000),
    min_choix SMALLINT NOT NULL DEFAULT 4 CHECK (min_choix BETWEEN 1 AND 20),
    max_choix SMALLINT NOT NULL DEFAULT 4 CHECK (max_choix BETWEEN 1 AND 20),
    limite DATE,
    etat TEXT NOT NULL DEFAULT 'brouillon' CHECK (etat IN ('brouillon', 'ouverte', 'close')),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_spe_campagne_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_spe_campagne_bornes_chk CHECK (max_choix >= min_choix)
);

CREATE TABLE IF NOT EXISTS ent_spe_classe (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    classe_id UUID NOT NULL REFERENCES ent_classe (id) ON DELETE CASCADE,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, campagne_id, classe_id),
    CONSTRAINT ent_spe_classe_campagne_fk FOREIGN KEY (etablissement_id, campagne_id)
        REFERENCES ent_spe_campagne (etablissement_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS ent_spe_creneau (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    specialite TEXT NOT NULL CHECK (char_length(btrim(specialite)) BETWEEN 1 AND 120),
    animateur_id UUID REFERENCES ent_user (id) ON DELETE SET NULL,
    animateur TEXT NOT NULL DEFAULT '' CHECK (char_length(animateur) <= 160),
    salle TEXT NOT NULL DEFAULT '' CHECK (char_length(salle) <= 80),
    jour DATE NOT NULL,
    debut TIME NOT NULL,
    fin TIME NOT NULL,
    places SMALLINT NOT NULL CHECK (places BETWEEN 1 AND 500),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_spe_creneau_uq UNIQUE (etablissement_id, campagne_id, id),
    CONSTRAINT ent_spe_creneau_horaire_chk CHECK (fin > debut),
    CONSTRAINT ent_spe_creneau_campagne_fk FOREIGN KEY (etablissement_id, campagne_id)
        REFERENCES ent_spe_campagne (etablissement_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS ent_spe_choix (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    eleve_id UUID NOT NULL REFERENCES ent_eleve (id) ON DELETE CASCADE,
    creneau_id UUID NOT NULL,
    -- Spécialité en minuscules : jamais deux fois la même pour un élève.
    specialite_cle TEXT NOT NULL,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, campagne_id, eleve_id, creneau_id),
    CONSTRAINT ent_spe_choix_specialite_uq UNIQUE (etablissement_id, campagne_id, eleve_id, specialite_cle),
    CONSTRAINT ent_spe_choix_creneau_fk FOREIGN KEY (etablissement_id, campagne_id, creneau_id)
        REFERENCES ent_spe_creneau (etablissement_id, campagne_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_spe_choix_creneau_idx ON ent_spe_choix (etablissement_id, creneau_id);

CREATE TABLE IF NOT EXISTS ent_spe_validation (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    eleve_id UUID NOT NULL REFERENCES ent_eleve (id) ON DELETE CASCADE,
    valide_par UUID NOT NULL,
    valide_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, campagne_id, eleve_id),
    CONSTRAINT ent_spe_validation_campagne_fk FOREIGN KEY (etablissement_id, campagne_id)
        REFERENCES ent_spe_campagne (etablissement_id, id) ON DELETE CASCADE
);

SELECT ent_rls_poser(ARRAY['ent_spe_campagne', 'ent_spe_classe', 'ent_spe_creneau', 'ent_spe_choix', 'ent_spe_validation']);
