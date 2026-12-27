-- 7800 — Socle 10 (emploi du temps), lots T8b et T16 : génération et réparation automatiques
-- (docs/socles/10_EMPLOI_DU_TEMPS.md §11).
--
-- Un calcul part d'une version et écrit sa proposition dans un NOUVEAU brouillon : jamais de publication automatique.
-- `ent_edt_generation_manque` dit, pour chaque séance non placée, combien de créneaux chaque motif écarte.
-- Additive, rejouable (E8). Aucune colonne JSON ni tableau (D-036). RLS d'établissement posée ici.

CREATE TABLE IF NOT EXISTS ent_edt_generation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    version_source_id UUID NOT NULL,
    version_id UUID,
    mode TEXT NOT NULL CHECK (mode IN ('completer', 'recalculer', 'reparer')),
    graine BIGINT NOT NULL,
    etat TEXT NOT NULL DEFAULT 'en_calcul' CHECK (etat IN ('en_calcul', 'terminee', 'echec')),
    motif_echec TEXT CHECK (motif_echec IS NULL OR motif_echec IN ('rien_a_placer', 'grille_absente', 'interrompu', 'erreur')),
    placees INTEGER NOT NULL DEFAULT 0,
    non_placees INTEGER NOT NULL DEFAULT 0,
    deplacees INTEGER NOT NULL DEFAULT 0,
    cours_sans_heures INTEGER NOT NULL DEFAULT 0,
    trous_classes INTEGER NOT NULL DEFAULT 0,
    trous_professeurs INTEGER NOT NULL DEFAULT 0,
    repetitions INTEGER NOT NULL DEFAULT 0,
    voeux_non_suivis INTEGER NOT NULL DEFAULT 0,
    budget_epuise BOOLEAN NOT NULL DEFAULT false,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    termine_le TIMESTAMPTZ,
    CONSTRAINT ent_edt_generation_id_etab_uq UNIQUE (id, etablissement_id),
    CONSTRAINT ent_edt_generation_fin_chk CHECK ((etat = 'en_calcul') = (termine_le IS NULL)),
    CONSTRAINT ent_edt_generation_annee_fk FOREIGN KEY (annee_id, etablissement_id)
        REFERENCES ent_annee_scolaire (id, etablissement_id),
    CONSTRAINT ent_edt_generation_source_fk FOREIGN KEY (version_source_id, etablissement_id)
        REFERENCES ent_edt_version (id, etablissement_id),
    CONSTRAINT ent_edt_generation_version_fk FOREIGN KEY (version_id, etablissement_id)
        REFERENCES ent_edt_version (id, etablissement_id)
);
CREATE INDEX IF NOT EXISTS ent_edt_generation_annee_idx ON ent_edt_generation (etablissement_id, annee_id, cree_le DESC);
-- Un seul calcul à la fois par établissement.
CREATE UNIQUE INDEX IF NOT EXISTS ent_edt_generation_en_cours_uq ON ent_edt_generation (etablissement_id)
    WHERE etat = 'en_calcul';

CREATE TABLE IF NOT EXISTS ent_edt_generation_manque (
    generation_id UUID NOT NULL,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    ordre INTEGER NOT NULL,
    cours_id UUID NOT NULL,
    duree SMALLINT NOT NULL,
    cases INTEGER NOT NULL,
    trop_long BOOLEAN NOT NULL,
    plage_fermee INTEGER NOT NULL,
    intervenant_indisponible INTEGER NOT NULL,
    intervenant_pris INTEGER NOT NULL,
    classe_prise INTEGER NOT NULL,
    salle_prise INTEGER NOT NULL,
    aucune_salle_du_type BOOLEAN NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (generation_id, ordre),
    CONSTRAINT ent_edt_generation_manque_fk FOREIGN KEY (generation_id, etablissement_id)
        REFERENCES ent_edt_generation (id, etablissement_id) ON DELETE CASCADE,
    CONSTRAINT ent_edt_generation_manque_cours_fk FOREIGN KEY (cours_id, etablissement_id)
        REFERENCES ent_cours (id, etablissement_id)
);

SELECT ent_rls_poser(ARRAY['ent_edt_generation', 'ent_edt_generation_manque']);
