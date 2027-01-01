-- Socle 35, lot IN5 : accusé de réception de la convocation et du relevé diffusé, par le convoqué. Table à part : la ligne du
-- convoqué ne s'écrit plus une fois la réunion tenue.
CREATE TABLE IF NOT EXISTS ent_inc_reunion_accuse (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    participant_id UUID NOT NULL,
    objet TEXT NOT NULL CHECK (objet IN ('convocation', 'releve')),
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (participant_id, objet),
    CONSTRAINT ent_inc_reunion_accuse_participant_fk FOREIGN KEY (etablissement_id, participant_id)
        REFERENCES ent_inc_reunion_participant (etablissement_id, id) ON DELETE RESTRICT
);
SELECT ent_rls_poser(ARRAY['ent_inc_reunion_accuse']);
