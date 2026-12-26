-- 6914 — Durée de conservation des demandes de remplacement de surveillants, réglable par établissement : par
-- défaut jusqu'à la fin de l'année scolaire qui suit celle du jour demandé. Additive et rejouable.
CREATE TABLE IF NOT EXISTS ent_rsv_reglage (
    etablissement_id UUID PRIMARY KEY
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annees_apres SMALLINT NOT NULL DEFAULT 1 CHECK (annees_apres BETWEEN 0 AND 10),
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    maj_par UUID NOT NULL
);

SELECT ent_rls_poser(ARRAY['ent_rsv_reglage']);
