-- 7010 — Simulateur d'effectifs et de moyens : scénarios, point de départ figé par niveau et par matière, ajustements
-- et estimation d'argent. Aucun nom ni identifiant d'élève ou de professeur. Le résultat n'est pas stocké.
-- Effectifs en élèves entiers, heures hebdomadaires en centièmes, taux en points de base. Additive et rejouable.
CREATE UNIQUE INDEX IF NOT EXISTS ent_niveau_etab_id_uq ON ent_niveau (etablissement_id, id);
CREATE UNIQUE INDEX IF NOT EXISTS ent_annee_scolaire_etab_id_uq ON ent_annee_scolaire (etablissement_id, id);

CREATE TABLE IF NOT EXISTS ent_sim_scenario (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 120),
    annee_base_id UUID NOT NULL,
    horizon SMALLINT NOT NULL CHECK (horizon BETWEEN 3 AND 5),
    reference BOOLEAN NOT NULL DEFAULT false,
    note TEXT NOT NULL DEFAULT '' CHECK (length(note) <= 2000),
    heures_poste SMALLINT NOT NULL DEFAULT 18 CHECK (heures_poste BETWEEN 1 AND 40),
    marge_heures_pct SMALLINT NOT NULL DEFAULT 0 CHECK (marge_heures_pct BETWEEN -50 AND 100),
    services_sans_heures INTEGER NOT NULL DEFAULT 0 CHECK (services_sans_heures >= 0),
    classes_sans_niveau INTEGER NOT NULL DEFAULT 0 CHECK (classes_sans_niveau >= 0),
    archive_le TIMESTAMPTZ,
    version INTEGER NOT NULL DEFAULT 1,
    cree_par UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sim_scenario_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_sim_scenario_annee_fk FOREIGN KEY (etablissement_id, annee_base_id)
        REFERENCES ent_annee_scolaire (etablissement_id, id)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_sim_scenario_reference_uq
    ON ent_sim_scenario (etablissement_id) WHERE reference AND archive_le IS NULL;

CREATE TABLE IF NOT EXISTS ent_sim_niveau (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    scenario_id UUID NOT NULL,
    niveau_id UUID NOT NULL,
    rang SMALLINT NOT NULL,
    effectif_base INTEGER NOT NULL CHECK (effectif_base BETWEEN 0 AND 100000),
    divisions_base INTEGER NOT NULL CHECK (divisions_base BETWEEN 0 AND 1000),
    heures_base_centiemes INTEGER NOT NULL CHECK (heures_base_centiemes BETWEEN 0 AND 10000000),
    niveau_suivant_id UUID,
    taux_montee_bp INTEGER NOT NULL CHECK (taux_montee_bp BETWEEN 0 AND 10000),
    taux_redoublement_bp INTEGER NOT NULL CHECK (taux_redoublement_bp BETWEEN 0 AND 10000),
    entrants_annuels INTEGER NOT NULL CHECK (entrants_annuels BETWEEN 0 AND 100000),
    eleves_par_division SMALLINT NOT NULL CHECK (eleves_par_division BETWEEN 1 AND 100),
    heures_par_division_centiemes INTEGER NOT NULL CHECK (heures_par_division_centiemes BETWEEN 0 AND 100000),
    origine TEXT NOT NULL CHECK (origine IN ('calculee', 'defaut', 'saisie')),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, scenario_id, niveau_id),
    CONSTRAINT ent_sim_niveau_taux_chk CHECK (taux_montee_bp + taux_redoublement_bp <= 10000),
    CONSTRAINT ent_sim_niveau_scenario_fk FOREIGN KEY (etablissement_id, scenario_id)
        REFERENCES ent_sim_scenario (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_sim_niveau_niveau_fk FOREIGN KEY (etablissement_id, niveau_id)
        REFERENCES ent_niveau (etablissement_id, id),
    CONSTRAINT ent_sim_niveau_suivant_fk FOREIGN KEY (etablissement_id, niveau_suivant_id)
        REFERENCES ent_niveau (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS ent_sim_matiere (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    scenario_id UUID NOT NULL,
    niveau_id UUID NOT NULL,
    matiere TEXT NOT NULL CHECK (length(matiere) BETWEEN 1 AND 200),
    heures_centiemes INTEGER NOT NULL CHECK (heures_centiemes >= 0),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, scenario_id, niveau_id, matiere),
    CONSTRAINT ent_sim_matiere_niveau_fk FOREIGN KEY (etablissement_id, scenario_id, niveau_id)
        REFERENCES ent_sim_niveau (etablissement_id, scenario_id, niveau_id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS ent_sim_ajustement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    scenario_id UUID NOT NULL,
    annee_rang SMALLINT NOT NULL CHECK (annee_rang BETWEEN 1 AND 5),
    niveau_id UUID NOT NULL,
    genre TEXT NOT NULL CHECK (genre IN ('eleves', 'divisions', 'heures')),
    valeur INTEGER NOT NULL CHECK (valeur BETWEEN -10000 AND 10000),
    libelle TEXT NOT NULL DEFAULT '' CHECK (length(libelle) <= 160),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sim_ajustement_niveau_fk FOREIGN KEY (etablissement_id, scenario_id, niveau_id)
        REFERENCES ent_sim_niveau (etablissement_id, scenario_id, niveau_id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_sim_ajustement_idx ON ent_sim_ajustement (etablissement_id, scenario_id);

CREATE TABLE IF NOT EXISTS ent_sim_budget (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    scenario_id UUID NOT NULL,
    recette_par_eleve_centimes BIGINT NOT NULL CHECK (recette_par_eleve_centimes BETWEEN 0 AND 100000000),
    cout_par_division_centimes BIGINT NOT NULL CHECK (cout_par_division_centimes BETWEEN 0 AND 10000000000),
    cout_heure_annuelle_centimes BIGINT NOT NULL CHECK (cout_heure_annuelle_centimes BETWEEN 0 AND 100000000),
    evolution_pct SMALLINT NOT NULL DEFAULT 0 CHECK (evolution_pct BETWEEN -20 AND 20),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, scenario_id),
    CONSTRAINT ent_sim_budget_scenario_fk FOREIGN KEY (etablissement_id, scenario_id)
        REFERENCES ent_sim_scenario (etablissement_id, id) ON DELETE CASCADE
);

SELECT ent_rls_poser(ARRAY['ent_sim_scenario', 'ent_sim_niveau', 'ent_sim_matiere', 'ent_sim_ajustement', 'ent_sim_budget']);
