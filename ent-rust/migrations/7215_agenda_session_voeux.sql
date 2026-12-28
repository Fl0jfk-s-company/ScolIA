-- 7215 — Socle 19, lot AG6 : répartition par vœux (les familles classent des créneaux, le gestionnaire
-- répartit). Rejouable.

ALTER TABLE ent_agenda_session ADD COLUMN IF NOT EXISTS par_voeux BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE ent_agenda_session ADD COLUMN IF NOT EXISTS repartie_le TIMESTAMPTZ;

CREATE TABLE IF NOT EXISTS ent_agenda_session_voeu (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    session_id UUID NOT NULL,
    creneau_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    depose_par_user_id UUID NOT NULL,
    origine TEXT NOT NULL CHECK (origine IN ('famille', 'eleve')),
    rang SMALLINT NOT NULL CHECK (rang BETWEEN 1 AND 10),
    accompagnants SMALLINT NOT NULL DEFAULT 0 CHECK (accompagnants BETWEEN 0 AND 10),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
    CONSTRAINT ent_agenda_session_voeu_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_agenda_session_voeu_rang_uq
        UNIQUE (etablissement_id, session_id, eleve_id, depose_par_user_id, rang),
    CONSTRAINT ent_agenda_session_voeu_creneau_fk FOREIGN KEY (etablissement_id, creneau_id)
        REFERENCES ent_agenda_session_creneau (etablissement_id, id) ON DELETE CASCADE
);

SELECT ent_rls_poser(ARRAY['ent_agenda_session_voeu']);
