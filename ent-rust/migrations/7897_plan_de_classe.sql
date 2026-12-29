-- Plan de classe (N5) : un plan par cours, une grille de rangs et de places, un élève par place.
-- Le professeur du cours le dispose ; la direction et la vie scolaire le lisent. Les noms ne sont pas recopiés.

CREATE TABLE IF NOT EXISTS ent_plan_classe (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    cours_id UUID NOT NULL,
    rangees SMALLINT NOT NULL CHECK (rangees BETWEEN 1 AND 12),
    colonnes SMALLINT NOT NULL CHECK (colonnes BETWEEN 1 AND 12),
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    modifie_par_user_id UUID NOT NULL,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_plan_classe_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_plan_classe_cours_uq UNIQUE (etablissement_id, cours_id),
    CONSTRAINT ent_plan_classe_cours_fk FOREIGN KEY (cours_id, etablissement_id)
        REFERENCES ent_cours (id, etablissement_id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS ent_plan_classe_place (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    plan_id UUID NOT NULL,
    rang SMALLINT NOT NULL CHECK (rang BETWEEN 1 AND 12),
    colonne SMALLINT NOT NULL CHECK (colonne BETWEEN 1 AND 12),
    eleve_id UUID NOT NULL,
    PRIMARY KEY (etablissement_id, plan_id, rang, colonne),
    CONSTRAINT ent_plan_classe_place_eleve_uq UNIQUE (etablissement_id, plan_id, eleve_id),
    CONSTRAINT ent_plan_classe_place_plan_fk FOREIGN KEY (etablissement_id, plan_id)
        REFERENCES ent_plan_classe (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_plan_classe_place_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES ent_eleve (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_plan_classe_place_eleve_idx ON ent_plan_classe_place (etablissement_id, eleve_id);

DO $$
DECLARE t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_plan_classe', 'ent_plan_classe_place'] LOOP
        EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', t);
        EXECUTE format('ALTER TABLE %I FORCE ROW LEVEL SECURITY', t);
        EXECUTE format('DROP POLICY IF EXISTS ent_rls_etablissement ON %I', t);
        EXECUTE format(
            'CREATE POLICY ent_rls_etablissement ON %I FOR ALL
                 USING (etablissement_id = (SELECT ent_rls_etablissement())
                     OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())))
                 WITH CHECK (etablissement_id = (SELECT ent_rls_etablissement())
                     OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())))', t);
    END LOOP;
END $$;
