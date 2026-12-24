-- 733 — Socle 42, lot V8a : délibération du conseil d'administration d'une sortie ou d'un voyage (public ; VOY-118, R-SV4, §8.2).
-- Une délibération (date, référence, sens) puis sa transmission à l'autorité de contrôle ; elle devient exécutoire 15 jours après la
-- transmission. Historique en ajout seul : la plus récente fait foi. Aucune donnée d'élève. Additive. RLS posée.

CREATE TABLE IF NOT EXISTS ent_sortie_deliberation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sortie_id UUID NOT NULL,
    decision TEXT NOT NULL CHECK (decision IN ('favorable', 'defavorable')),
    deliberation_le DATE NOT NULL,
    reference TEXT CHECK (reference IS NULL OR length(btrim(reference)) BETWEEN 1 AND 60),
    transmise_le DATE,
    executoire_le DATE GENERATED ALWAYS AS (transmise_le + 15) STORED,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par_user_id UUID NOT NULL,
    CONSTRAINT ent_sortie_deliberation_dates_chk CHECK (transmise_le IS NULL OR transmise_le >= deliberation_le),
    CONSTRAINT ent_sortie_deliberation_sortie_fk FOREIGN KEY (etablissement_id, sortie_id)
        REFERENCES ent_sortie (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_sortie_deliberation_sortie_idx
    ON ent_sortie_deliberation (etablissement_id, sortie_id, cree_le DESC);

DROP TRIGGER IF EXISTS ent_sortie_deliberation_immuable ON ent_sortie_deliberation;
CREATE TRIGGER ent_sortie_deliberation_immuable
    BEFORE UPDATE OR DELETE ON ent_sortie_deliberation
    FOR EACH ROW EXECUTE FUNCTION ent_sortie_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_sortie_deliberation']);
