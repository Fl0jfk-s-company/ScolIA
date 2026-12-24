-- 732 — Socle 42, lot V3a : appel de départ et constat du retour (conception 42 §15.2, VOY-128, VOY-202, VOY-129, VOY-207, R-SV24, R-SV31).
-- Un appel de départ (sortie « prête » → « en cours ») et un constat de retour complet (→ « rentrée ») : des chiffres et un auteur,
-- jamais un nom d'élève (le détail par participant est dans ent_sortie_participant_fait). Ajout seul. Additive. RLS posée.

CREATE TABLE IF NOT EXISTS ent_sortie_appel (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sortie_id UUID NOT NULL,
    type TEXT NOT NULL CHECK (type IN ('depart', 'retour')),
    fait_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    fait_par_user_id UUID NOT NULL,
    attendus INTEGER NOT NULL CHECK (attendus >= 0),
    presents INTEGER NOT NULL CHECK (presents >= 0),
    absents INTEGER NOT NULL CHECK (absents >= 0),
    CONSTRAINT ent_sortie_appel_uq UNIQUE (etablissement_id, sortie_id, type),
    CONSTRAINT ent_sortie_appel_sortie_fk FOREIGN KEY (etablissement_id, sortie_id)
        REFERENCES ent_sortie (etablissement_id, id)
);

DROP TRIGGER IF EXISTS ent_sortie_appel_immuable ON ent_sortie_appel;
CREATE TRIGGER ent_sortie_appel_immuable
    BEFORE UPDATE OR DELETE ON ent_sortie_appel
    FOR EACH ROW EXECUTE FUNCTION ent_sortie_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_sortie_appel']);
