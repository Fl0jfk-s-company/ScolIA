-- Socle 14, AS3 et AS5 : suivi d'une demande de sortie (annulation, départ, retour, nécessité impérieuse),
-- restrictions de sortie et départs sans autorisation.

ALTER TABLE ent_sortie_demande
    ADD COLUMN IF NOT EXISTS annulee_le TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS annulee_par UUID REFERENCES ent_user (id),
    ADD COLUMN IF NOT EXISTS sortie_le TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS sortie_par UUID REFERENCES ent_user (id),
    ADD COLUMN IF NOT EXISTS retour_le TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS retour_par UUID REFERENCES ent_user (id),
    ADD COLUMN IF NOT EXISTS imperieuse BOOLEAN NOT NULL DEFAULT false,
    ADD COLUMN IF NOT EXISTS appel_note TEXT NOT NULL DEFAULT '';

CREATE TABLE IF NOT EXISTS ent_sortie_restriction (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    eleve_id         UUID NOT NULL REFERENCES ent_eleve (id),
    motif            TEXT NOT NULL,
    du               DATE NOT NULL,
    au               DATE NOT NULL,
    temporaire       BOOLEAN NOT NULL DEFAULT false,
    posee_par        UUID NOT NULL REFERENCES ent_user (id),
    posee_le         TIMESTAMPTZ NOT NULL,
    levee_par        UUID REFERENCES ent_user (id),
    levee_le         TIMESTAMPTZ,
    cree_le          TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sortie_restriction_motif_chk CHECK (char_length(trim(motif)) BETWEEN 1 AND 200),
    CONSTRAINT ent_sortie_restriction_dates_chk CHECK (au >= du)
);

CREATE INDEX IF NOT EXISTS ent_sortie_restriction_eleve_idx
    ON ent_sortie_restriction (etablissement_id, eleve_id, au);

CREATE TABLE IF NOT EXISTS ent_sortie_parti (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    eleve_id         UUID NOT NULL REFERENCES ent_eleve (id),
    auteur_id        UUID NOT NULL REFERENCES ent_user (id),
    note             TEXT NOT NULL DEFAULT '',
    constate_le      TIMESTAMPTZ NOT NULL,
    cree_le          TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sortie_parti_note_chk CHECK (char_length(note) <= 200)
);

CREATE INDEX IF NOT EXISTS ent_sortie_parti_idx ON ent_sortie_parti (etablissement_id, constate_le DESC);

SELECT ent_rls_poser(ARRAY['ent_sortie_restriction', 'ent_sortie_parti']);
