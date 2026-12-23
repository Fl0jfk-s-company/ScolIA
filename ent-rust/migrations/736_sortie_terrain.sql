-- 736 — Socle 42, lot V5a : pendant la sortie (points de situation, retard de retour, incidents) et réunion des parents
-- (conception 42 §15, VOY-126, VOY-169, VOY-185 à VOY-187, VOY-208, VOY-209, R-SV3, R-SV31).
-- Un événement de terrain = un fait daté en ajout seul. Il ne PART JAMAIS vers les familles par lui-même (R-SV3) : `avis_propose`
-- marque seulement qu'un avis est proposé à la direction ; un incident grave ne propose aucun avis sans décision de la direction.
-- La réunion des parents est un rendez-vous modifiable (version), son historique est au journal de la sortie. Additive. RLS posée.

CREATE TABLE IF NOT EXISTS ent_sortie_terrain (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sortie_id UUID NOT NULL,
    type TEXT NOT NULL CHECK (type IN ('point_situation', 'retard_retour', 'incident_transport', 'incident_grave')),
    texte TEXT NOT NULL CHECK (length(btrim(texte)) BETWEEN 1 AND 2000),
    nouvelle_heure_retour TIMESTAMPTZ,
    avis_propose BOOLEAN NOT NULL DEFAULT false,
    fait_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    fait_par_user_id UUID NOT NULL,
    CONSTRAINT ent_sortie_terrain_retard_ck CHECK ((type = 'retard_retour') = (nouvelle_heure_retour IS NOT NULL)),
    CONSTRAINT ent_sortie_terrain_grave_ck CHECK (type <> 'incident_grave' OR NOT avis_propose),
    CONSTRAINT ent_sortie_terrain_sortie_fk FOREIGN KEY (etablissement_id, sortie_id)
        REFERENCES ent_sortie (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_sortie_terrain_sortie_idx ON ent_sortie_terrain (etablissement_id, sortie_id, fait_le);

DROP TRIGGER IF EXISTS ent_sortie_terrain_immuable ON ent_sortie_terrain;
CREATE TRIGGER ent_sortie_terrain_immuable
    BEFORE UPDATE OR DELETE ON ent_sortie_terrain
    FOR EACH ROW EXECUTE FUNCTION ent_sortie_ajout_seul();

CREATE TABLE IF NOT EXISTS ent_sortie_reunion (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sortie_id UUID NOT NULL,
    planifiee_le TIMESTAMPTZ NOT NULL,
    lieu TEXT NOT NULL CHECK (length(btrim(lieu)) BETWEEN 1 AND 300),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_par_user_id UUID NOT NULL,
    version INTEGER NOT NULL DEFAULT 1,
    CONSTRAINT ent_sortie_reunion_uq UNIQUE (etablissement_id, sortie_id),
    CONSTRAINT ent_sortie_reunion_sortie_fk FOREIGN KEY (etablissement_id, sortie_id)
        REFERENCES ent_sortie (etablissement_id, id)
);

SELECT ent_rls_poser(ARRAY['ent_sortie_terrain', 'ent_sortie_reunion']);
