-- 450 — Socle 10 (emploi du temps), lot T6 : contraintes d'établissement (docs/socles/10_EMPLOI_DU_TEMPS.md §12.4, §21.2,
-- EDT-122, EDT-123, EDT-125). Remplace la partie « établissement » de `ent_edt_contrainte` (083), qui reste lisible jusqu'à T11.
--
-- Une contrainte d'établissement a une NATURE (plage interdite, pause minimale, amplitude maximale, plafond de trous, réunion
-- régulière, temps de déplacement entre deux sites, verrou de lieu, indisponibilité de lieu), une CIBLE typée (établissement
-- entier, site, niveau, classe, groupe, lieu, couple de sites : colonnes à clé étrangère, jamais de texte libre ni de JSON,
-- D-036), une FORCE (dure ou souple) et, si elle est souple, un NIVEAU (faible, normal, fort : trois niveaux, jamais de
-- poids numérique, S-81). Une contrainte retirée reste en base (`retiree_le`) : le moteur de génération (T8) et le
-- diagnostic (T7) relisent l'historique ; une contrainte n'est jamais supprimée.
-- Aucune donnée de personne : une contrainte d'établissement ne vise jamais un agent (les indisponibilités des personnes sont
-- des vœux, 451). Additive, rejouable (E8). RLS en 456.

CREATE TABLE IF NOT EXISTS ent_edt_contrainte_etab (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN (
        'plage_interdite', 'pause_minimale', 'amplitude_max', 'trous_max', 'reunion_reguliere',
        'deplacement_sites', 'verrou_lieu', 'lieu_indisponible')),
    -- Cible : au plus une des colonnes ci-dessous est posée (aucune = l'établissement entier) ; `site2_id` ne sert qu'au
    -- temps de déplacement (couple de sites).
    site_id UUID REFERENCES ent_site (id),
    site2_id UUID REFERENCES ent_site (id),
    niveau_id UUID REFERENCES ent_niveau (id),
    classe_id UUID REFERENCES ent_classe (id),
    groupe_id UUID REFERENCES ent_groupe (id),
    lieu_id UUID REFERENCES ent_salle (id),
    jour_semaine SMALLINT CHECK (jour_semaine IS NULL OR jour_semaine BETWEEN 1 AND 7),
    heure_debut TIME,
    heure_fin TIME,
    -- Minutes (pause, amplitude, déplacement) ou nombre de trous (plafond), selon la nature.
    valeur SMALLINT CHECK (valeur IS NULL OR valeur BETWEEN 0 AND 1440),
    valable_du DATE,
    valable_au DATE,
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 160),
    force TEXT NOT NULL DEFAULT 'dure' CHECK (force IN ('dure', 'souple')),
    niveau TEXT CHECK (niveau IS NULL OR niveau IN ('faible', 'normal', 'fort')),
    origine TEXT NOT NULL DEFAULT 'saisie' CHECK (origine IN ('saisie', 'reprise', 'reconduction')),
    -- Contrainte de 083 d'où vient une reprise (idempotence de la reprise).
    reprise_de_id UUID,
    cree_par UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    retiree_le TIMESTAMPTZ,
    retiree_par UUID,
    CONSTRAINT ent_edt_ce_force_chk CHECK ((force = 'souple') = (niveau IS NOT NULL)),
    CONSTRAINT ent_edt_ce_dates_chk CHECK (valable_au IS NULL OR valable_du IS NULL OR valable_au >= valable_du),
    CONSTRAINT ent_edt_ce_heures_chk CHECK (heure_fin IS NULL OR heure_debut IS NULL OR heure_fin > heure_debut),
    CONSTRAINT ent_edt_ce_cible_chk CHECK (
        (site_id IS NOT NULL)::int + (niveau_id IS NOT NULL)::int + (classe_id IS NOT NULL)::int
        + (groupe_id IS NOT NULL)::int + (lieu_id IS NOT NULL)::int <= 1),
    CONSTRAINT ent_edt_ce_retrait_chk CHECK ((retiree_le IS NULL) = (retiree_par IS NULL)),
    CONSTRAINT ent_edt_ce_forme_chk CHECK (CASE nature
        WHEN 'plage_interdite' THEN heure_debut IS NOT NULL AND heure_fin IS NOT NULL
        WHEN 'reunion_reguliere' THEN jour_semaine IS NOT NULL AND heure_debut IS NOT NULL AND heure_fin IS NOT NULL
        WHEN 'pause_minimale' THEN valeur IS NOT NULL AND valeur > 0
        WHEN 'amplitude_max' THEN valeur IS NOT NULL AND valeur > 0
        WHEN 'trous_max' THEN valeur IS NOT NULL
        WHEN 'deplacement_sites' THEN valeur IS NOT NULL AND valeur > 0 AND site_id IS NOT NULL AND site2_id IS NOT NULL
             AND site_id <> site2_id
        WHEN 'verrou_lieu' THEN lieu_id IS NOT NULL AND jour_semaine IS NOT NULL AND heure_debut IS NOT NULL AND heure_fin IS NOT NULL
        WHEN 'lieu_indisponible' THEN lieu_id IS NOT NULL
        ELSE false END),
    CONSTRAINT ent_edt_ce_site2_chk CHECK (site2_id IS NULL OR nature = 'deplacement_sites')
);

CREATE INDEX IF NOT EXISTS ent_edt_ce_annee_idx ON ent_edt_contrainte_etab (etablissement_id, annee_id, nature)
    WHERE retiree_le IS NULL;
CREATE UNIQUE INDEX IF NOT EXISTS ent_edt_ce_reprise_uq ON ent_edt_contrainte_etab (etablissement_id, reprise_de_id)
    WHERE reprise_de_id IS NOT NULL;

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_edt_ce_annee_fk') THEN
        ALTER TABLE ent_edt_contrainte_etab ADD CONSTRAINT ent_edt_ce_annee_fk
            FOREIGN KEY (annee_id, etablissement_id) REFERENCES ent_annee_scolaire (id, etablissement_id);
    END IF;
END
$$;
