-- 2784 — Socle 39 (stages), lot ST1 (b) : le stage (dossier), ses horaires, ses activités et son journal
-- (STG-162, 163, 175, 178 à 187). Réf. : docs/socles/39_STAGES.md §8.1, §12.3, §25. Additive, rejouable, sans JSON.
-- Écart assumé avec §25 : les heures sont des minutes depuis minuit (SMALLINT) et non des TIME, pour
-- représenter 24:00 comme fin de journée sans ambiguïté. Les exigences sont CALCULÉES par le serveur
-- (projection) ; la table des dérogations arrive avec le lot ST2 (2787).

CREATE TABLE IF NOT EXISTS ent_stage (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    periode_id UUID,
    dispositif_code TEXT NOT NULL REFERENCES ref_stage_dispositif (code),
    entreprise_id UUID,
    site_id UUID,
    tuteur_contact_id UUID,
    signataire_contact_id UUID,
    referent_personne_id UUID,
    du DATE,
    au DATE,
    etat TEXT NOT NULL DEFAULT 'recherche' CHECK (etat IN (
        'recherche', 'trouve', 'en_preparation', 'a_valider', 'a_corriger', 'a_signer', 'signe',
        'en_cours', 'interrompu', 'rompu', 'termine', 'evalue', 'clos', 'annule')),
    travaux_reglementes BOOLEAN NOT NULL DEFAULT false,
    suivi_mode TEXT CHECK (suivi_mode IS NULL OR suivi_mode IN ('sur_site', 'distance', 'mixte')),
    source TEXT NOT NULL DEFAULT 'scolia'
        CHECK (source IN ('scolia', 'reprise_nextjs', 'reprise_rust_082', 'import_plateforme', 'papier')),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par_personne_id UUID,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    version INTEGER NOT NULL DEFAULT 1 CHECK (version > 0),
    CONSTRAINT ent_stage_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_dates_chk CHECK ((du IS NULL) = (au IS NULL) AND (du IS NULL OR au >= du)),
    CONSTRAINT ent_stage_duree_chk CHECK (du IS NULL OR au - du <= 366),
    CONSTRAINT ent_stage_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_stage_periode_fk FOREIGN KEY (etablissement_id, periode_id)
        REFERENCES ent_stage_periode (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_stage_entreprise_fk FOREIGN KEY (etablissement_id, entreprise_id)
        REFERENCES ent_entreprise (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_stage_site_fk FOREIGN KEY (etablissement_id, site_id)
        REFERENCES ent_entreprise_site (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_stage_tuteur_fk FOREIGN KEY (etablissement_id, tuteur_contact_id)
        REFERENCES ent_entreprise_contact (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_stage_signataire_fk FOREIGN KEY (etablissement_id, signataire_contact_id)
        REFERENCES ent_entreprise_contact (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_stage_referent_fk FOREIGN KEY (etablissement_id, referent_personne_id)
        REFERENCES ent_personne (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_stage_cree_par_fk FOREIGN KEY (etablissement_id, cree_par_personne_id)
        REFERENCES ent_personne (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_stage_eleve_idx ON ent_stage (etablissement_id, eleve_id, du);
CREATE INDEX IF NOT EXISTS ent_stage_periode_idx ON ent_stage (etablissement_id, periode_id);
CREATE INDEX IF NOT EXISTS ent_stage_etat_idx ON ent_stage (etablissement_id, etat);

-- RS-09 : un élève n'a pas deux stages en vigueur (ni en recherche, ni annulés) qui se chevauchent.
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_stage_chevauchement_excl') THEN
        ALTER TABLE ent_stage ADD CONSTRAINT ent_stage_chevauchement_excl
            EXCLUDE USING gist (etablissement_id WITH =, eleve_id WITH =, daterange(du, au, '[]') WITH &&)
            WHERE (etat NOT IN ('recherche', 'annule') AND du IS NOT NULL);
    END IF;
END $$;

-- Semaine type : une ligne par plage (STG-180). 1 = lundi … 7 = dimanche.
CREATE TABLE IF NOT EXISTS ent_stage_horaire_type (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    stage_id UUID NOT NULL,
    jour_semaine SMALLINT NOT NULL CHECK (jour_semaine BETWEEN 1 AND 7),
    debut_min SMALLINT NOT NULL CHECK (debut_min BETWEEN 0 AND 1439),
    fin_min SMALLINT NOT NULL CHECK (fin_min BETWEEN 1 AND 1440),
    ordre SMALLINT NOT NULL DEFAULT 0,
    CONSTRAINT ent_stage_horaire_type_ordre_chk CHECK (fin_min > debut_min),
    CONSTRAINT ent_stage_horaire_type_stage_fk FOREIGN KEY (etablissement_id, stage_id)
        REFERENCES ent_stage (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_stage_horaire_type_stage_idx ON ent_stage_horaire_type (etablissement_id, stage_id);

-- Exceptions : le jour remplace la semaine type. Un jour sans plage (debut_min NULL) = jour non travaillé (STG-181).
CREATE TABLE IF NOT EXISTS ent_stage_horaire_exception (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    stage_id UUID NOT NULL,
    jour DATE NOT NULL,
    debut_min SMALLINT CHECK (debut_min IS NULL OR debut_min BETWEEN 0 AND 1439),
    fin_min SMALLINT CHECK (fin_min IS NULL OR fin_min BETWEEN 1 AND 1440),
    ordre SMALLINT NOT NULL DEFAULT 0,
    CONSTRAINT ent_stage_horaire_exception_plage_chk CHECK (
        (debut_min IS NULL AND fin_min IS NULL) OR (debut_min IS NOT NULL AND fin_min IS NOT NULL AND fin_min > debut_min)),
    CONSTRAINT ent_stage_horaire_exception_stage_fk FOREIGN KEY (etablissement_id, stage_id)
        REFERENCES ent_stage (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_stage_horaire_exception_stage_idx ON ent_stage_horaire_exception (etablissement_id, stage_id, jour);

-- Activités confiées (STG-168, version simple : libellé libre court ; le lien au référentiel du 22 viendra en ST5).
CREATE TABLE IF NOT EXISTS ent_stage_activite (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    stage_id UUID NOT NULL,
    ordre SMALLINT NOT NULL CHECK (ordre BETWEEN 0 AND 49),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 300),
    CONSTRAINT ent_stage_activite_stage_fk FOREIGN KEY (etablissement_id, stage_id)
        REFERENCES ent_stage (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_stage_activite_stage_idx ON ent_stage_activite (etablissement_id, stage_id, ordre);

-- Journal : ajout seul. Chaque transition porte son auteur, son motif et l'état de départ.
CREATE TABLE IF NOT EXISTS ent_stage_fait (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    stage_id UUID NOT NULL,
    a TIMESTAMPTZ NOT NULL DEFAULT now(),
    type TEXT NOT NULL CHECK (type ~ '^[a-z][a-z_]{1,39}$'),
    etat_avant TEXT,
    etat_apres TEXT,
    motif_texte TEXT CHECK (motif_texte IS NULL OR length(motif_texte) <= 500),
    acteur_type TEXT NOT NULL CHECK (acteur_type IN ('personne', 'contact', 'systeme')),
    acteur_ref UUID,
    CONSTRAINT ent_stage_fait_stage_fk FOREIGN KEY (etablissement_id, stage_id)
        REFERENCES ent_stage (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_stage_fait_stage_idx ON ent_stage_fait (etablissement_id, stage_id, a);

CREATE OR REPLACE FUNCTION ent_stage_ajout_seul() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    RAISE EXCEPTION '% est en ajout seul (% interdit) : corriger par un nouveau fait', TG_TABLE_NAME, TG_OP
        USING ERRCODE = '42501';
END
$$;
DROP TRIGGER IF EXISTS ent_stage_fait_ajout_seul ON ent_stage_fait;
CREATE TRIGGER ent_stage_fait_ajout_seul
    BEFORE UPDATE OR DELETE ON ent_stage_fait
    FOR EACH ROW EXECUTE FUNCTION ent_stage_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_stage', 'ent_stage_horaire_type', 'ent_stage_horaire_exception',
                           'ent_stage_activite', 'ent_stage_fait']);
