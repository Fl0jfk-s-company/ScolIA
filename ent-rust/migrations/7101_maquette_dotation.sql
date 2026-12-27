-- Socle 5, lot S10 : maquette horaire et dotation en heures. Additive et rejouable.

CREATE TABLE IF NOT EXISTS ent_maquette_horaire (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    offre_id UUID NOT NULL,
    -- NULL : tous les niveaux de l'offre.
    niveau_id UUID,
    heures_eleve NUMERIC(4, 2) NOT NULL CHECK (heures_eleve > 0 AND heures_eleve <= 40),
    heures_dedoublement NUMERIC(4, 2) NOT NULL DEFAULT 0
        CHECK (heures_dedoublement >= 0 AND heures_dedoublement <= 40),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_par UUID,
    FOREIGN KEY (annee_id, etablissement_id) REFERENCES ent_annee_scolaire (id, etablissement_id),
    FOREIGN KEY (offre_id, etablissement_id) REFERENCES ent_offre_enseignement (id, etablissement_id),
    FOREIGN KEY (niveau_id, etablissement_id) REFERENCES ent_niveau (id, etablissement_id)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_maquette_unique
    ON ent_maquette_horaire (etablissement_id, annee_id, offre_id, niveau_id) NULLS NOT DISTINCT;

CREATE TABLE IF NOT EXISTS ent_dotation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('heures_poste', 'heures_supplementaires', 'autre')),
    heures NUMERIC(7, 2) NOT NULL CHECK (heures > 0),
    source TEXT CHECK (source IS NULL OR length(source) <= 200),
    notifiee_le DATE,
    annulee_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par UUID,
    FOREIGN KEY (annee_id, etablissement_id) REFERENCES ent_annee_scolaire (id, etablissement_id)
);
CREATE INDEX IF NOT EXISTS ent_dotation_annee ON ent_dotation (etablissement_id, annee_id);

DO $$
DECLARE t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_maquette_horaire', 'ent_dotation']
    LOOP
        EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', t);
        EXECUTE format('ALTER TABLE %I FORCE ROW LEVEL SECURITY', t);
        EXECUTE format('DROP POLICY IF EXISTS ent_rls_etablissement ON %I', t);
        EXECUTE format($p$CREATE POLICY ent_rls_etablissement ON %I FOR ALL
            USING (etablissement_id = (SELECT ent_rls_etablissement())
                OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())))
            WITH CHECK (etablissement_id = (SELECT ent_rls_etablissement())
                OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())))$p$, t);
    END LOOP;
END $$;
