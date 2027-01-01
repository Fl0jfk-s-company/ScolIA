-- Socle 42, lot V1 (VOY-272) : répartition des chambres d'un séjour. Seuls une place et le drapeau « accessible »
-- sont portés : aucun motif, aucun diagnostic.
CREATE UNIQUE INDEX IF NOT EXISTS ent_sortie_encadrant_etab_id_uq
    ON ent_sortie_encadrant (etablissement_id, id);

CREATE TABLE IF NOT EXISTS ent_sortie_chambre (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sortie_id UUID NOT NULL,
    ordre INTEGER NOT NULL,
    libelle TEXT NOT NULL CHECK (char_length(libelle) BETWEEN 1 AND 60),
    accessible BOOLEAN NOT NULL DEFAULT false,
    capacite INTEGER NOT NULL CHECK (capacite BETWEEN 1 AND 30),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sortie_chambre_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_sortie_chambre_libelle_uq UNIQUE (sortie_id, libelle),
    CONSTRAINT ent_sortie_chambre_sortie_fk FOREIGN KEY (etablissement_id, sortie_id)
        REFERENCES ent_sortie (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS ent_sortie_chambre_occupant (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    chambre_id UUID NOT NULL,
    participant_id UUID,
    encadrant_id UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sortie_chambre_occupant_un_chk CHECK (num_nonnulls(participant_id, encadrant_id) = 1),
    CONSTRAINT ent_sortie_chambre_occupant_participant_uq UNIQUE (participant_id),
    CONSTRAINT ent_sortie_chambre_occupant_encadrant_uq UNIQUE (encadrant_id),
    CONSTRAINT ent_sortie_chambre_occupant_chambre_fk FOREIGN KEY (etablissement_id, chambre_id)
        REFERENCES ent_sortie_chambre (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_sortie_chambre_occupant_participant_fk FOREIGN KEY (etablissement_id, participant_id)
        REFERENCES ent_sortie_participant (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_sortie_chambre_occupant_encadrant_fk FOREIGN KEY (etablissement_id, encadrant_id)
        REFERENCES ent_sortie_encadrant (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_sortie_chambre_occupant_chambre_idx
    ON ent_sortie_chambre_occupant (etablissement_id, chambre_id);

SELECT ent_rls_poser(ARRAY['ent_sortie_chambre', 'ent_sortie_chambre_occupant']);
