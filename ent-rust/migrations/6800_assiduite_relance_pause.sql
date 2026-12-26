-- Pause des relances d'absence pour un élève (deuil, hospitalisation, accord avec la famille) :
-- date de fin obligatoire et raison courte. Rejouable.
CREATE TABLE IF NOT EXISTS ent_asd_relance_pause (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    du DATE NOT NULL,
    jusqu_au DATE NOT NULL,
    motif TEXT NOT NULL CHECK (length(btrim(motif)) BETWEEN 1 AND 200),
    pose_par_user_id UUID NOT NULL,
    pose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    leve_le TIMESTAMPTZ,
    leve_par_user_id UUID,
    CONSTRAINT ent_asd_relance_pause_dates_chk CHECK (jusqu_au >= du),
    CONSTRAINT ent_asd_relance_pause_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES ent_eleve (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_asd_relance_pause_eleve_idx
    ON ent_asd_relance_pause (etablissement_id, eleve_id) WHERE leve_le IS NULL;
SELECT ent_rls_poser(ARRAY['ent_asd_relance_pause']);
