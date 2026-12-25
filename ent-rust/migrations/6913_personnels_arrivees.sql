-- 6913 — Liste de contrôle d'arrivée d'un agent : les points sont réglables par établissement, le suivi est par
-- agent. Additive et rejouable.
CREATE TABLE IF NOT EXISTS ent_arrivee_point (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    libelle TEXT NOT NULL CHECK (length(libelle) BETWEEN 1 AND 160),
    ordre INTEGER NOT NULL DEFAULT 0,
    -- Un point retiré n'est plus proposé ; ce qui a été coché reste.
    retire_le TIMESTAMPTZ,
    CONSTRAINT ent_arrivee_point_uq UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS ent_arrivee_fait (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    agent_id UUID NOT NULL,
    point_id UUID NOT NULL,
    fait_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    fait_par UUID NOT NULL,
    PRIMARY KEY (etablissement_id, agent_id, point_id),
    CONSTRAINT ent_arrivee_fait_agent_fk FOREIGN KEY (etablissement_id, agent_id)
        REFERENCES ent_agent (etablissement_id, id),
    CONSTRAINT ent_arrivee_fait_point_fk FOREIGN KEY (etablissement_id, point_id)
        REFERENCES ent_arrivee_point (etablissement_id, id)
);

SELECT ent_rls_poser(ARRAY['ent_arrivee_point', 'ent_arrivee_fait']);
