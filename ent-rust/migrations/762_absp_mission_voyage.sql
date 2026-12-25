-- 762 — Absences « en mission » préparées depuis les ordres de mission d'une sortie : le lien permet de ne pas
-- les préparer deux fois et de les retirer si la sortie est annulée. Additive et rejouable.
CREATE TABLE IF NOT EXISTS ent_absp_mission_sortie (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sortie_id UUID NOT NULL,
    agent_id UUID NOT NULL,
    absence_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, sortie_id, agent_id, absence_id),
    CONSTRAINT ent_absp_mission_sortie_absence_fk FOREIGN KEY (etablissement_id, absence_id)
        REFERENCES ent_absp_absence (etablissement_id, id) ON DELETE CASCADE
);

SELECT ent_rls_poser(ARRAY['ent_absp_mission_sortie']);
