-- 7000 — Anniversaires : jour et mois seulement pour le personnel (jamais l'année), et retrait à la demande pour les élèves
-- comme pour les agents. Additive et rejouable.
CREATE TABLE IF NOT EXISTS ent_agent_anniversaire (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    agent_id UUID NOT NULL,
    jour SMALLINT NOT NULL,
    mois SMALLINT NOT NULL CHECK (mois BETWEEN 1 AND 12),
    saisi_par UUID,
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, agent_id),
    CONSTRAINT ent_agent_anniversaire_jour_chk CHECK (
        jour >= 1 AND jour <= CASE WHEN mois IN (4, 6, 9, 11) THEN 30 WHEN mois = 2 THEN 29 ELSE 31 END),
    CONSTRAINT ent_agent_anniversaire_agent_fk FOREIGN KEY (etablissement_id, agent_id)
        REFERENCES ent_agent (etablissement_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS ent_anniversaire_retrait (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID,
    agent_id UUID,
    demande_par UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_anniversaire_retrait_cible_chk CHECK ((eleve_id IS NULL) <> (agent_id IS NULL)),
    CONSTRAINT ent_anniversaire_retrait_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES ent_eleve (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_anniversaire_retrait_agent_fk FOREIGN KEY (etablissement_id, agent_id)
        REFERENCES ent_agent (etablissement_id, id) ON DELETE CASCADE
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_anniversaire_retrait_eleve_uq
    ON ent_anniversaire_retrait (etablissement_id, eleve_id) WHERE eleve_id IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS ent_anniversaire_retrait_agent_uq
    ON ent_anniversaire_retrait (etablissement_id, agent_id) WHERE agent_id IS NOT NULL;

SELECT ent_rls_poser(ARRAY['ent_agent_anniversaire', 'ent_anniversaire_retrait']);
