-- Socle 3, I12 : instantanés datés des prévisions d'effectifs, pour comparer à la même date de
-- l'année précédente. Les chiffres en direct se calculent ; rien d'autre n'est stocké.

CREATE TABLE IF NOT EXISTS ent_inscription_prevision_instantane (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_cible TEXT NOT NULL CHECK (annee_cible ~ '^[0-9]{4}-[0-9]{4}$'),
    taux_reinscription SMALLINT NOT NULL CHECK (taux_reinscription BETWEEN 0 AND 100),
    taux_desistement SMALLINT NOT NULL CHECK (taux_desistement BETWEEN 0 AND 100),
    lignes JSONB NOT NULL,
    pris_par UUID,
    pris_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS ent_inscription_prevision_instantane_idx
    ON ent_inscription_prevision_instantane (etablissement_id, annee_cible, pris_le DESC);

SELECT ent_rls_poser(ARRAY['ent_inscription_prevision_instantane']);
