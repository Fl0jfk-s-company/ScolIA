-- 3023 — Socle 51, lot PBA3 : BTS (référentiel des épreuves, classes, habilitation au CCF de la formation, candidats, modes d'épreuve,
-- bénéfices de notes, pont vers le CCF d'EX11, crédits par épreuve, attestation descriptive). Conception :
-- `LOTS_POSTBAC_PBA3_CONCEPTION.md` (C. éduc. D643-15, D643-19 à D643-23, D643-25, D643-33, D643-34).
-- Additive et rejouable. Aucune colonne JSON, tableau ni BYTEA. Les fonctions fixent leur `search_path`. Les fonctions d'EX11 ne sont
-- PAS modifiées : la garde « CCF seulement si le mode du candidat est CCF » est un second déclencheur posé ici.

CREATE EXTENSION IF NOT EXISTS btree_gist;

-- ───────────────────────────── 1. Référentiel ─────────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_bts_referentiel (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    unite_id UUID NOT NULL,
    specialite_code TEXT NOT NULL CHECK (specialite_code ~ '^[A-Z0-9_]{2,20}$'),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 200),
    arrete_reference TEXT NOT NULL CHECK (char_length(btrim(arrete_reference)) BETWEEN 1 AND 300),
    premiere_session SMALLINT NOT NULL CHECK (premiere_session BETWEEN 2000 AND 2100),
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    etat TEXT NOT NULL DEFAULT 'brouillon' CHECK (etat IN ('brouillon', 'publie', 'remplace')),
    publie_par UUID,
    publie_le TIMESTAMPTZ,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_bts_referentiel_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_bts_referentiel_version_uq UNIQUE (etablissement_id, unite_id, specialite_code, version),
    CONSTRAINT ent_bts_referentiel_publie_chk CHECK ((etat = 'brouillon') = (publie_le IS NULL) AND (publie_le IS NULL) = (publie_par IS NULL)),
    CONSTRAINT ent_bts_referentiel_unite_fk FOREIGN KEY (etablissement_id, unite_id)
        REFERENCES public.ent_postbac_unite (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_bts_referentiel_publie_uq
    ON public.ent_bts_referentiel (etablissement_id, unite_id, specialite_code) WHERE etat = 'publie';

CREATE TABLE IF NOT EXISTS public.ent_bts_epreuve (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    referentiel_id UUID NOT NULL,
    code TEXT NOT NULL CHECK (code ~ '^E[0-9]{1,2}[A-Z0-9]?$' OR code ~ '^EF[0-9]$'),
    unite_code TEXT NOT NULL CHECK (unite_code ~ '^U[0-9]{1,2}[A-Z0-9]?$' OR unite_code ~ '^UF[0-9]$'),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 200),
    coefficient NUMERIC(4, 2) NOT NULL CHECK (coefficient > 0),
    credits SMALLINT NOT NULL CHECK (credits BETWEEN 0 AND 120),
    facultative BOOLEAN NOT NULL DEFAULT false,
    forme_voies_ccf TEXT NOT NULL CHECK (forme_voies_ccf IN ('ccf', 'ponctuel')),
    nature TEXT NOT NULL CHECK (nature IN ('ecrit', 'oral', 'pratique')),
    discipline TEXT NOT NULL CHECK (discipline ~ '^[a-z][a-z0-9_]{1,39}$'),
    annee_formation SMALLINT CHECK (annee_formation IS NULL OR annee_formation IN (1, 2)),
    bloc_rncp_code TEXT CHECK (bloc_rncp_code IS NULL OR char_length(btrim(bloc_rncp_code)) BETWEEN 1 AND 40),
    matiere_id UUID,
    ordre SMALLINT NOT NULL DEFAULT 0,
    CONSTRAINT ent_bts_epreuve_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_bts_epreuve_code_uq UNIQUE (etablissement_id, referentiel_id, code),
    CONSTRAINT ent_bts_epreuve_facultative_chk CHECK (NOT facultative OR credits = 0),
    CONSTRAINT ent_bts_epreuve_referentiel_fk FOREIGN KEY (etablissement_id, referentiel_id)
        REFERENCES public.ent_bts_referentiel (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_bts_epreuve_matiere_fk FOREIGN KEY (matiere_id, etablissement_id)
        REFERENCES public.ent_matiere (id, etablissement_id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_bts_stage_exigence (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    referentiel_id UUID NOT NULL,
    voie TEXT NOT NULL CHECK (voie IN ('scolaire', 'formation_continue')),
    annee_formation SMALLINT CHECK (annee_formation IS NULL OR annee_formation IN (1, 2)),
    semaines_min SMALLINT NOT NULL CHECK (semaines_min BETWEEN 1 AND 52),
    semaines_max SMALLINT CHECK (semaines_max IS NULL OR semaines_max BETWEEN 1 AND 52),
    epreuve_id UUID,
    CONSTRAINT ent_bts_stage_exigence_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_bts_stage_exigence_bornes_chk CHECK (semaines_max IS NULL OR semaines_max >= semaines_min),
    CONSTRAINT ent_bts_stage_exigence_referentiel_fk FOREIGN KEY (etablissement_id, referentiel_id)
        REFERENCES public.ent_bts_referentiel (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_bts_stage_exigence_epreuve_fk FOREIGN KEY (etablissement_id, epreuve_id)
        REFERENCES public.ent_bts_epreuve (etablissement_id, id) ON DELETE RESTRICT
);

-- Un référentiel : unité de nature section_bts ou ufa ; une version publiée est figée (seul l'état passe à `remplace`) ; on publie
-- seulement à 120 crédits obligatoires et au plus 2 épreuves facultatives (D643-33).
CREATE OR REPLACE FUNCTION public.ent_bts_referentiel_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_nature TEXT;
    v_total INTEGER;
    v_fac INTEGER;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_bts_referentiel : un référentiel ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'INSERT' THEN
        SELECT nature INTO v_nature FROM public.ent_postbac_unite WHERE etablissement_id = NEW.etablissement_id AND id = NEW.unite_id;
        IF v_nature IS NULL OR v_nature NOT IN ('section_bts', 'ufa') THEN
            RAISE EXCEPTION 'ent_bts_referentiel : l''unité doit être une section de BTS ou une UFA' USING ERRCODE = '23514';
        END IF;
        IF NEW.etat <> 'brouillon' THEN
            RAISE EXCEPTION 'ent_bts_referentiel : un référentiel naît en brouillon' USING ERRCODE = '23514';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.unite_id IS DISTINCT FROM OLD.unite_id
       OR NEW.specialite_code IS DISTINCT FROM OLD.specialite_code OR NEW.version IS DISTINCT FROM OLD.version
       OR NEW.cree_par IS DISTINCT FROM OLD.cree_par OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'ent_bts_referentiel : unité, spécialité et version ne changent pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.etat = 'remplace' THEN
        RAISE EXCEPTION 'ent_bts_referentiel : une version remplacée ne change plus' USING ERRCODE = '23514';
    END IF;
    IF OLD.etat = 'publie' THEN
        IF NEW.etat <> 'remplace' OR NEW.libelle IS DISTINCT FROM OLD.libelle OR NEW.arrete_reference IS DISTINCT FROM OLD.arrete_reference
           OR NEW.premiere_session IS DISTINCT FROM OLD.premiere_session OR NEW.publie_par IS DISTINCT FROM OLD.publie_par
           OR NEW.publie_le IS DISTINCT FROM OLD.publie_le THEN
            RAISE EXCEPTION 'ent_bts_referentiel : une version publiée est figée' USING ERRCODE = '23514';
        END IF;
        RETURN NEW;
    END IF;
    -- brouillon : modifiable, ou publié sous conditions.
    IF NEW.etat = 'remplace' THEN
        RAISE EXCEPTION 'ent_bts_referentiel : un brouillon ne passe pas à « remplacé »' USING ERRCODE = '23514';
    END IF;
    IF NEW.etat = 'publie' THEN
        SELECT COALESCE(SUM(credits) FILTER (WHERE NOT facultative), 0), COUNT(*) FILTER (WHERE facultative)
          INTO v_total, v_fac FROM public.ent_bts_epreuve WHERE etablissement_id = NEW.etablissement_id AND referentiel_id = NEW.id;
        IF v_total <> 120 THEN
            RAISE EXCEPTION 'ent_bts_referentiel : les épreuves obligatoires portent % crédits au lieu de 120', v_total USING ERRCODE = '23514';
        END IF;
        IF v_fac > 2 THEN
            RAISE EXCEPTION 'ent_bts_referentiel : au plus deux épreuves facultatives' USING ERRCODE = '23514';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_bts_referentiel_garde_trg ON public.ent_bts_referentiel;
CREATE TRIGGER ent_bts_referentiel_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_bts_referentiel
    FOR EACH ROW EXECUTE FUNCTION public.ent_bts_referentiel_garde();

-- Épreuves et exigences de stage : écrites seulement tant que le référentiel est en brouillon.
CREATE OR REPLACE FUNCTION public.ent_bts_referentiel_brouillon_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_etat TEXT;
    v_ref UUID;
    v_etab UUID;
BEGIN
    IF TG_OP = 'DELETE' THEN v_ref := OLD.referentiel_id; v_etab := OLD.etablissement_id; ELSE v_ref := NEW.referentiel_id; v_etab := NEW.etablissement_id; END IF;
    SELECT etat INTO v_etat FROM public.ent_bts_referentiel WHERE etablissement_id = v_etab AND id = v_ref;
    IF v_etat IS DISTINCT FROM 'brouillon' THEN
        RAISE EXCEPTION '% : le référentiel n''est plus en brouillon', TG_TABLE_NAME USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'DELETE' THEN RETURN OLD; END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_bts_epreuve_garde_trg ON public.ent_bts_epreuve;
CREATE TRIGGER ent_bts_epreuve_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_bts_epreuve
    FOR EACH ROW EXECUTE FUNCTION public.ent_bts_referentiel_brouillon_garde();
DROP TRIGGER IF EXISTS ent_bts_stage_exigence_garde_trg ON public.ent_bts_stage_exigence;
CREATE TRIGGER ent_bts_stage_exigence_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_bts_stage_exigence
    FOR EACH ROW EXECUTE FUNCTION public.ent_bts_referentiel_brouillon_garde();

-- ───────────────────────────── 2. Classes et habilitation de la formation ─────────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_bts_classe (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    unite_id UUID NOT NULL,
    annee_id UUID NOT NULL,
    classe_id UUID NOT NULL,
    annee_formation SMALLINT NOT NULL CHECK (annee_formation IN (1, 2)),
    referentiel_id UUID NOT NULL,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_bts_classe_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_bts_classe_classe_uq UNIQUE (etablissement_id, annee_id, classe_id),
    CONSTRAINT ent_bts_classe_unite_fk FOREIGN KEY (etablissement_id, unite_id)
        REFERENCES public.ent_postbac_unite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_bts_classe_annee_fk FOREIGN KEY (etablissement_id, annee_id)
        REFERENCES public.ent_annee_scolaire (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_bts_classe_classe_fk FOREIGN KEY (etablissement_id, classe_id)
        REFERENCES public.ent_classe (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_bts_classe_referentiel_fk FOREIGN KEY (etablissement_id, referentiel_id)
        REFERENCES public.ent_bts_referentiel (etablissement_id, id) ON DELETE RESTRICT
);

-- Habilitation de la FORMATION au CCF (distincte de l'habilitation des évaluateurs d'EX11, R-PBA : D643-19 à D643-21).
CREATE TABLE IF NOT EXISTS public.ent_bts_habilitation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    unite_id UUID NOT NULL,
    specialite_code TEXT NOT NULL CHECK (specialite_code ~ '^[A-Z0-9_]{2,20}$'),
    voie TEXT NOT NULL CHECK (voie IN ('scolaire', 'apprentissage', 'formation_continue')),
    fondement TEXT NOT NULL CHECK (fondement IN ('plein_droit_contrat', 'plein_droit_cfa_public', 'arrete_recteur')),
    du DATE NOT NULL,
    au DATE,
    arrete_objet_id UUID,
    retire_le DATE,
    retrait_motif TEXT CHECK (retrait_motif IS NULL OR char_length(btrim(retrait_motif)) BETWEEN 1 AND 300),
    declare_par UUID NOT NULL,
    declare_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_bts_habilitation_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_bts_habilitation_arrete_chk CHECK (
        fondement <> 'arrete_recteur' OR (arrete_objet_id IS NOT NULL AND au IS NOT NULL AND au > du AND au <= du + interval '5 years')),
    CONSTRAINT ent_bts_habilitation_contrat_chk CHECK (fondement <> 'plein_droit_contrat' OR voie = 'scolaire'),
    CONSTRAINT ent_bts_habilitation_cfa_public_chk CHECK (fondement <> 'plein_droit_cfa_public' OR voie = 'apprentissage'),
    CONSTRAINT ent_bts_habilitation_dates_chk CHECK (au IS NULL OR au > du),
    CONSTRAINT ent_bts_habilitation_retrait_chk CHECK ((retire_le IS NULL) = (retrait_motif IS NULL)),
    CONSTRAINT ent_bts_habilitation_unite_fk FOREIGN KEY (etablissement_id, unite_id)
        REFERENCES public.ent_postbac_unite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_bts_habilitation_arrete_fk FOREIGN KEY (etablissement_id, arrete_objet_id)
        REFERENCES public.ent_objet (etablissement_id, id) ON DELETE RESTRICT
);
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_bts_habilitation_chevauchement_ex') THEN
        ALTER TABLE public.ent_bts_habilitation ADD CONSTRAINT ent_bts_habilitation_chevauchement_ex EXCLUDE USING gist (
            etablissement_id WITH =, unite_id WITH =, specialite_code WITH =, voie WITH =,
            daterange(du, COALESCE(LEAST(au, retire_le), 'infinity'::date), '[)') WITH &&)
            WHERE (retire_le IS NULL OR retire_le > du);
    END IF;
END
$$;

-- Seuls `retire_le` et `retrait_motif` se posent, une fois ; aucune suppression.
CREATE OR REPLACE FUNCTION public.ent_bts_habilitation_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_bts_habilitation : une habilitation ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.retire_le IS NOT NULL THEN
        RAISE EXCEPTION 'ent_bts_habilitation : une habilitation retirée ne change plus' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.unite_id IS DISTINCT FROM OLD.unite_id
       OR NEW.specialite_code IS DISTINCT FROM OLD.specialite_code OR NEW.voie IS DISTINCT FROM OLD.voie
       OR NEW.fondement IS DISTINCT FROM OLD.fondement OR NEW.du IS DISTINCT FROM OLD.du OR NEW.au IS DISTINCT FROM OLD.au
       OR NEW.arrete_objet_id IS DISTINCT FROM OLD.arrete_objet_id OR NEW.declare_par IS DISTINCT FROM OLD.declare_par
       OR NEW.declare_le IS DISTINCT FROM OLD.declare_le THEN
        RAISE EXCEPTION 'ent_bts_habilitation : seul le retrait se pose' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_bts_habilitation_garde_trg ON public.ent_bts_habilitation;
CREATE TRIGGER ent_bts_habilitation_garde_trg BEFORE UPDATE OR DELETE ON public.ent_bts_habilitation
    FOR EACH ROW EXECUTE FUNCTION public.ent_bts_habilitation_garde();

-- ───────────────────────────── 3. Candidats, bénéfices, modes ─────────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_bts_candidat (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    referentiel_id UUID NOT NULL,
    session SMALLINT NOT NULL CHECK (session BETWEEN 2000 AND 2100),
    voie TEXT NOT NULL CHECK (voie IN ('scolaire', 'apprentissage', 'formation_continue', 'distance', 'individuel')),
    forme TEXT NOT NULL DEFAULT 'globale' CHECK (forme IN ('globale', 'progressive')),
    derogation_forme_objet_id UUID,
    exa_session_id UUID,
    exa_inscription_id UUID,
    etat TEXT NOT NULL DEFAULT 'actif' CHECK (etat IN ('actif', 'retire')),
    retire_le TIMESTAMPTZ,
    retrait_motif TEXT CHECK (retrait_motif IS NULL OR char_length(btrim(retrait_motif)) BETWEEN 1 AND 300),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_bts_candidat_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_bts_candidat_forme_chk CHECK (
        forme = 'globale' OR voie IN ('formation_continue', 'distance', 'individuel') OR derogation_forme_objet_id IS NOT NULL),
    CONSTRAINT ent_bts_candidat_retrait_chk CHECK ((etat = 'retire') = (retire_le IS NOT NULL AND retrait_motif IS NOT NULL)),
    CONSTRAINT ent_bts_candidat_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_bts_candidat_referentiel_fk FOREIGN KEY (etablissement_id, referentiel_id)
        REFERENCES public.ent_bts_referentiel (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_bts_candidat_derogation_fk FOREIGN KEY (etablissement_id, derogation_forme_objet_id)
        REFERENCES public.ent_objet (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_bts_candidat_exa_session_fk FOREIGN KEY (etablissement_id, exa_session_id)
        REFERENCES public.ent_exa_session (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_bts_candidat_actif_uq
    ON public.ent_bts_candidat (etablissement_id, eleve_id, session) WHERE etat = 'actif';
CREATE INDEX IF NOT EXISTS ent_bts_candidat_referentiel_idx ON public.ent_bts_candidat (etablissement_id, referentiel_id, session);

-- La forme (globale ou progressive) est un choix définitif (D643-22) ; l'identité du candidat ne change pas ; un retrait est définitif.
CREATE OR REPLACE FUNCTION public.ent_bts_candidat_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_bts_candidat : un candidat ne se supprime pas (retrait motivé)' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id
       OR NEW.referentiel_id IS DISTINCT FROM OLD.referentiel_id OR NEW.session IS DISTINCT FROM OLD.session
       OR NEW.voie IS DISTINCT FROM OLD.voie OR NEW.forme IS DISTINCT FROM OLD.forme
       OR NEW.derogation_forme_objet_id IS DISTINCT FROM OLD.derogation_forme_objet_id
       OR NEW.cree_par IS DISTINCT FROM OLD.cree_par OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'ent_bts_candidat : élève, spécialité, session, voie et forme ne changent pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.etat = 'retire' THEN
        RAISE EXCEPTION 'ent_bts_candidat : un candidat retiré ne change plus' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_bts_candidat_garde_trg ON public.ent_bts_candidat;
CREATE TRIGGER ent_bts_candidat_garde_trg BEFORE UPDATE OR DELETE ON public.ent_bts_candidat
    FOR EACH ROW EXECUTE FUNCTION public.ent_bts_candidat_garde();

CREATE TABLE IF NOT EXISTS public.ent_bts_benefice (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    specialite_code TEXT NOT NULL CHECK (specialite_code ~ '^[A-Z0-9_]{2,20}$'),
    epreuve_code TEXT NOT NULL CHECK (epreuve_code ~ '^E[0-9]{1,2}[A-Z0-9]?$' OR epreuve_code ~ '^EF[0-9]$'),
    note NUMERIC(4, 2) NOT NULL CHECK (note BETWEEN 0 AND 20),
    session_obtention SMALLINT NOT NULL CHECK (session_obtention BETWEEN 2000 AND 2100),
    valable_jusqu_session SMALLINT NOT NULL,
    forme_origine TEXT NOT NULL CHECK (forme_origine IN ('globale', 'progressive')),
    releve_objet_id UUID NOT NULL,
    renonce_le TIMESTAMPTZ,
    renonce_par UUID,
    saisi_par UUID NOT NULL,
    saisi_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_bts_benefice_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_bts_benefice_valable_chk CHECK (valable_jusqu_session = session_obtention + 5),
    CONSTRAINT ent_bts_benefice_note_chk CHECK (note >= 10 OR forme_origine = 'progressive'),
    CONSTRAINT ent_bts_benefice_renonce_chk CHECK ((renonce_le IS NULL) = (renonce_par IS NULL)),
    CONSTRAINT ent_bts_benefice_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_bts_benefice_releve_fk FOREIGN KEY (etablissement_id, releve_objet_id)
        REFERENCES public.ent_objet (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_bts_benefice_vivant_uq
    ON public.ent_bts_benefice (etablissement_id, eleve_id, specialite_code, epreuve_code, session_obtention) WHERE renonce_le IS NULL;

-- Seule la renonciation s'écrit, une fois et définitivement (D643-15) ; aucune suppression.
CREATE OR REPLACE FUNCTION public.ent_bts_benefice_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_bts_benefice : un bénéfice ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.renonce_le IS NOT NULL THEN
        RAISE EXCEPTION 'ent_bts_benefice : la renonciation est définitive' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id
       OR NEW.specialite_code IS DISTINCT FROM OLD.specialite_code OR NEW.epreuve_code IS DISTINCT FROM OLD.epreuve_code
       OR NEW.note IS DISTINCT FROM OLD.note OR NEW.session_obtention IS DISTINCT FROM OLD.session_obtention
       OR NEW.valable_jusqu_session IS DISTINCT FROM OLD.valable_jusqu_session OR NEW.forme_origine IS DISTINCT FROM OLD.forme_origine
       OR NEW.releve_objet_id IS DISTINCT FROM OLD.releve_objet_id OR NEW.saisi_par IS DISTINCT FROM OLD.saisi_par
       OR NEW.saisi_le IS DISTINCT FROM OLD.saisi_le THEN
        RAISE EXCEPTION 'ent_bts_benefice : seule la renonciation s''écrit' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_bts_benefice_garde_trg ON public.ent_bts_benefice;
CREATE TRIGGER ent_bts_benefice_garde_trg BEFORE UPDATE OR DELETE ON public.ent_bts_benefice
    FOR EACH ROW EXECUTE FUNCTION public.ent_bts_benefice_garde();

CREATE TABLE IF NOT EXISTS public.ent_bts_mode (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    candidat_id UUID NOT NULL,
    epreuve_id UUID NOT NULL,
    version INTEGER NOT NULL CHECK (version >= 1),
    mode TEXT NOT NULL CHECK (mode IN ('ccf', 'ponctuel', 'benefice', 'dispense')),
    origine TEXT NOT NULL CHECK (origine IN ('deduit', 'decision')),
    motif TEXT CHECK (motif IS NULL OR char_length(btrim(motif)) BETWEEN 1 AND 300),
    piece_objet_id UUID,
    benefice_id UUID,
    decide_par UUID NOT NULL,
    decide_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_bts_mode_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_bts_mode_version_uq UNIQUE (etablissement_id, candidat_id, epreuve_id, version),
    CONSTRAINT ent_bts_mode_motif_chk CHECK (origine = 'deduit' OR motif IS NOT NULL),
    CONSTRAINT ent_bts_mode_benefice_chk CHECK ((mode = 'benefice') = (benefice_id IS NOT NULL)),
    CONSTRAINT ent_bts_mode_dispense_chk CHECK (mode <> 'dispense' OR motif IS NOT NULL),
    CONSTRAINT ent_bts_mode_candidat_fk FOREIGN KEY (etablissement_id, candidat_id)
        REFERENCES public.ent_bts_candidat (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_bts_mode_epreuve_fk FOREIGN KEY (etablissement_id, epreuve_id)
        REFERENCES public.ent_bts_epreuve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_bts_mode_benefice_fk FOREIGN KEY (etablissement_id, benefice_id)
        REFERENCES public.ent_bts_benefice (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_bts_mode_piece_fk FOREIGN KEY (etablissement_id, piece_objet_id)
        REFERENCES public.ent_objet (etablissement_id, id) ON DELETE RESTRICT
);

-- Ajout seul ; la version monte d'un cran ; `ccf` exige une épreuve prévue en CCF et une habilitation de la formation pour la voie ;
-- `benefice` exige un bénéfice du même élève, de la même épreuve, valable à la session et non renoncé ; aucune nouvelle version
-- une fois qu'une évaluation de CCF retenue existe pour ce candidat sur cette épreuve.
CREATE OR REPLACE FUNCTION public.ent_bts_mode_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_prec INTEGER;
    v_eleve UUID;
    v_ref UUID;
    v_voie TEXT;
    v_session SMALLINT;
    v_forme TEXT;
    v_ep_ref UUID;
    v_ep_code TEXT;
    v_unite UUID;
    v_spec TEXT;
BEGIN
    IF TG_OP <> 'INSERT' THEN
        RAISE EXCEPTION 'ent_bts_mode : journal en ajout seul (modification et suppression interdites)' USING ERRCODE = '23514';
    END IF;
    SELECT eleve_id, referentiel_id, voie, session INTO v_eleve, v_ref, v_voie, v_session
      FROM public.ent_bts_candidat WHERE etablissement_id = NEW.etablissement_id AND id = NEW.candidat_id;
    SELECT referentiel_id, forme_voies_ccf, code INTO v_ep_ref, v_forme, v_ep_code
      FROM public.ent_bts_epreuve WHERE etablissement_id = NEW.etablissement_id AND id = NEW.epreuve_id;
    IF v_ref IS DISTINCT FROM v_ep_ref THEN
        RAISE EXCEPTION 'ent_bts_mode : l''épreuve n''appartient pas au référentiel du candidat' USING ERRCODE = '23514';
    END IF;
    SELECT COALESCE(MAX(version), 0) INTO v_prec FROM public.ent_bts_mode
     WHERE etablissement_id = NEW.etablissement_id AND candidat_id = NEW.candidat_id AND epreuve_id = NEW.epreuve_id;
    IF NEW.version <> v_prec + 1 THEN
        RAISE EXCEPTION 'ent_bts_mode : la version monte d''un cran' USING ERRCODE = '23514';
    END IF;
    IF EXISTS (SELECT 1 FROM public.ent_exa_ccf_evaluation ev
                 JOIN public.ent_bts_ccf_lien l ON l.etablissement_id = ev.etablissement_id AND l.situation_id = ev.situation_id
                 JOIN public.ent_exa_candidat xc ON xc.etablissement_id = ev.etablissement_id AND xc.id = ev.candidat_id
                 -- La session du candidat : un redoublant évalué à la session précédente reste libre pour la suivante.
                 JOIN public.ent_bts_exa_epreuve x ON x.etablissement_id = xc.etablissement_id AND x.exa_epreuve_id = xc.epreuve_id AND x.session = v_session
                WHERE ev.etablissement_id = NEW.etablissement_id AND l.epreuve_id = NEW.epreuve_id AND xc.eleve_id = v_eleve
                  AND ev.statut = 'evalue') THEN
        RAISE EXCEPTION 'ent_bts_mode : une évaluation de CCF existe déjà, le mode ne change plus' USING ERRCODE = '23514';
    END IF;
    IF NEW.mode = 'ccf' THEN
        IF v_forme <> 'ccf' THEN
            RAISE EXCEPTION 'ent_bts_mode : l''épreuve n''est pas prévue en CCF par le règlement particulier' USING ERRCODE = '23514';
        END IF;
        IF v_voie IN ('distance', 'individuel') THEN
            RAISE EXCEPTION 'ent_bts_mode : cette voie passe toutes les épreuves en ponctuel (D643-19)' USING ERRCODE = '23514';
        END IF;
        SELECT r.unite_id, r.specialite_code INTO v_unite, v_spec FROM public.ent_bts_referentiel r WHERE r.etablissement_id = NEW.etablissement_id AND r.id = v_ref;
        IF NOT EXISTS (SELECT 1 FROM public.ent_bts_habilitation h
                        WHERE h.etablissement_id = NEW.etablissement_id AND h.unite_id = v_unite AND h.specialite_code = v_spec AND h.voie = v_voie
                          AND h.du <= public.ent_jour_etablissement(NEW.etablissement_id)
                          AND (h.au IS NULL OR public.ent_jour_etablissement(NEW.etablissement_id) < h.au)
                          AND (h.retire_le IS NULL OR public.ent_jour_etablissement(NEW.etablissement_id) < h.retire_le)) THEN
            RAISE EXCEPTION 'ent_bts_mode : aucune habilitation de la formation au CCF pour cette voie' USING ERRCODE = '23514';
        END IF;
    ELSIF NEW.mode = 'benefice' THEN
        SELECT r.specialite_code INTO v_spec FROM public.ent_bts_referentiel r WHERE r.etablissement_id = NEW.etablissement_id AND r.id = v_ref;
        IF NOT EXISTS (SELECT 1 FROM public.ent_bts_benefice b
                        WHERE b.etablissement_id = NEW.etablissement_id AND b.id = NEW.benefice_id AND b.eleve_id = v_eleve
                          AND b.specialite_code = v_spec AND b.epreuve_code = v_ep_code
                          AND b.valable_jusqu_session >= v_session AND b.renonce_le IS NULL) THEN
            RAISE EXCEPTION 'ent_bts_mode : bénéfice absent, échu, renoncé ou d''un autre élève' USING ERRCODE = '23514';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_bts_mode_garde_trg ON public.ent_bts_mode;

-- ───────────────────────────── 4. Pont vers le CCF d'EX11 ─────────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_bts_ccf_lien (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    situation_id UUID NOT NULL,
    epreuve_id UUID NOT NULL,
    lie_par UUID NOT NULL,
    lie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, situation_id),
    CONSTRAINT ent_bts_ccf_lien_situation_fk FOREIGN KEY (etablissement_id, situation_id)
        REFERENCES public.ent_exa_ccf_situation (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_bts_ccf_lien_epreuve_fk FOREIGN KEY (etablissement_id, epreuve_id)
        REFERENCES public.ent_bts_epreuve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_bts_ccf_lien_epreuve_idx ON public.ent_bts_ccf_lien (etablissement_id, epreuve_id);

CREATE OR REPLACE FUNCTION public.ent_bts_ccf_lien_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION 'ent_bts_ccf_lien : un lien ne se modifie ni ne se supprime' USING ERRCODE = '23514';
END;
$$;
DROP TRIGGER IF EXISTS ent_bts_ccf_lien_garde_trg ON public.ent_bts_ccf_lien;
CREATE TRIGGER ent_bts_ccf_lien_garde_trg BEFORE UPDATE OR DELETE ON public.ent_bts_ccf_lien
    FOR EACH ROW EXECUTE FUNCTION public.ent_bts_ccf_lien_garde();


-- Correspondance entre une épreuve du référentiel et l'épreuve EX2 qui la porte pour une session (jamais devinée par le libellé).
CREATE TABLE IF NOT EXISTS public.ent_bts_exa_epreuve (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    exa_epreuve_id UUID NOT NULL,
    epreuve_id UUID NOT NULL,
    session SMALLINT NOT NULL CHECK (session BETWEEN 2000 AND 2100),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, exa_epreuve_id),
    CONSTRAINT ent_bts_exa_epreuve_uq UNIQUE (etablissement_id, epreuve_id, session),
    CONSTRAINT ent_bts_exa_epreuve_exa_fk FOREIGN KEY (etablissement_id, exa_epreuve_id)
        REFERENCES public.ent_exa_epreuve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_bts_exa_epreuve_epreuve_fk FOREIGN KEY (etablissement_id, epreuve_id)
        REFERENCES public.ent_bts_epreuve (etablissement_id, id) ON DELETE RESTRICT
);
DROP TRIGGER IF EXISTS ent_bts_exa_epreuve_garde_trg ON public.ent_bts_exa_epreuve;
CREATE TRIGGER ent_bts_exa_epreuve_garde_trg BEFORE UPDATE OR DELETE ON public.ent_bts_exa_epreuve
    FOR EACH ROW EXECUTE FUNCTION public.ent_bts_ccf_lien_garde();

-- Mode d'un candidat posé APRÈS le lien (le trigger du mode lit le lien) : on arme maintenant la garde d'ajout seul du mode.
CREATE TRIGGER ent_bts_mode_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_bts_mode
    FOR EACH ROW EXECUTE FUNCTION public.ent_bts_mode_garde();

-- Une situation de remplacement (lignée EX11) hérite du lien de la situation remplacée.
CREATE OR REPLACE FUNCTION public.ent_bts_ccf_remplacement_lien() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF NEW.remplace_id IS NOT NULL THEN
        INSERT INTO public.ent_bts_ccf_lien (etablissement_id, situation_id, epreuve_id, lie_par)
        SELECT l.etablissement_id, NEW.id, l.epreuve_id, NEW.cree_par
          FROM public.ent_bts_ccf_lien l WHERE l.etablissement_id = NEW.etablissement_id AND l.situation_id = NEW.remplace_id
        ON CONFLICT DO NOTHING;
    END IF;
    -- Toute situation posée sur une épreuve d'examen que PBA3 gère est liée d'office à l'épreuve de BTS : la garde d'évaluation
    -- ne dépend donc pas du chemin de création (routes d'EX11 comprises).
    INSERT INTO public.ent_bts_ccf_lien (etablissement_id, situation_id, epreuve_id, lie_par)
    SELECT x.etablissement_id, NEW.id, x.epreuve_id, NEW.cree_par
      FROM public.ent_bts_exa_epreuve x WHERE x.etablissement_id = NEW.etablissement_id AND x.exa_epreuve_id = NEW.epreuve_id
    ON CONFLICT DO NOTHING;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_bts_ccf_remplacement_lien_trg ON public.ent_exa_ccf_situation;
CREATE TRIGGER ent_bts_ccf_remplacement_lien_trg AFTER INSERT ON public.ent_exa_ccf_situation
    FOR EACH ROW EXECUTE FUNCTION public.ent_bts_ccf_remplacement_lien();

-- Garde posée sur les évaluations d'EX11 sans toucher à leurs fonctions : une situation liée à une épreuve de BTS n'évalue en CCF
-- que les candidats dont le dernier mode pour cette épreuve est `ccf`. Une situation non liée n'est pas concernée.
CREATE OR REPLACE FUNCTION public.ent_bts_ccf_evaluation_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_epreuve UUID;
    v_eleve UUID;
    v_session SMALLINT;
    v_mode TEXT;
BEGIN
    SELECT epreuve_id INTO v_epreuve FROM public.ent_bts_ccf_lien WHERE etablissement_id = NEW.etablissement_id AND situation_id = NEW.situation_id;
    IF v_epreuve IS NULL THEN
        RETURN NEW;
    END IF;
    SELECT xc.eleve_id, x.session INTO v_eleve, v_session
      FROM public.ent_exa_candidat xc
      LEFT JOIN public.ent_bts_exa_epreuve x ON x.etablissement_id = xc.etablissement_id AND x.exa_epreuve_id = xc.epreuve_id
     WHERE xc.etablissement_id = NEW.etablissement_id AND xc.id = NEW.candidat_id;
    SELECT m.mode INTO v_mode
      FROM public.ent_bts_mode m
      JOIN public.ent_bts_candidat c ON c.etablissement_id = m.etablissement_id AND c.id = m.candidat_id
     WHERE m.etablissement_id = NEW.etablissement_id AND m.epreuve_id = v_epreuve AND c.eleve_id = v_eleve AND c.etat = 'actif'
       AND (v_session IS NULL OR c.session = v_session)
     ORDER BY c.session DESC, m.version DESC LIMIT 1;
    IF v_mode IS DISTINCT FROM 'ccf' THEN
        RAISE EXCEPTION 'ent_bts_ccf_evaluation : candidat en épreuve ponctuelle (ou sans mode décidé) : pas d''évaluation de CCF' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_bts_ccf_evaluation_garde_trg ON public.ent_exa_ccf_evaluation;
CREATE TRIGGER ent_bts_ccf_evaluation_garde_trg BEFORE INSERT ON public.ent_exa_ccf_evaluation
    FOR EACH ROW EXECUTE FUNCTION public.ent_bts_ccf_evaluation_garde();

-- ───────────────────────────── 5. Crédits et attestation (D643-33, D643-34) ─────────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_bts_credit (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    referentiel_id UUID NOT NULL,
    epreuve_id UUID NOT NULL,
    version INTEGER NOT NULL CHECK (version >= 1),
    acquis BOOLEAN NOT NULL,
    credits SMALLINT NOT NULL CHECK (credits BETWEEN 0 AND 120),
    fondement TEXT NOT NULL CHECK (fondement IN ('unite_validee', 'benefice', 'diplome', 'retrait')),
    preuve_objet_id UUID,
    motif TEXT CHECK (motif IS NULL OR char_length(btrim(motif)) BETWEEN 1 AND 300),
    decide_par UUID NOT NULL,
    decide_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_bts_credit_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_bts_credit_version_uq UNIQUE (etablissement_id, eleve_id, epreuve_id, version),
    CONSTRAINT ent_bts_credit_acquis_chk CHECK (acquis OR credits = 0),
    CONSTRAINT ent_bts_credit_retrait_chk CHECK ((fondement = 'retrait') = (NOT acquis) AND (fondement <> 'retrait' OR motif IS NOT NULL)),
    CONSTRAINT ent_bts_credit_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_bts_credit_epreuve_fk FOREIGN KEY (etablissement_id, epreuve_id)
        REFERENCES public.ent_bts_epreuve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_bts_credit_preuve_fk FOREIGN KEY (etablissement_id, preuve_objet_id)
        REFERENCES public.ent_objet (etablissement_id, id) ON DELETE RESTRICT
);

-- Ajout seul ; les crédits d'une épreuve acquise sont toujours ceux du référentiel (jamais saisis) ; une épreuve facultative ne porte rien.
CREATE OR REPLACE FUNCTION public.ent_bts_credit_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_credits SMALLINT;
    v_ref UUID;
    v_prec INTEGER;
BEGIN
    IF TG_OP <> 'INSERT' THEN
        RAISE EXCEPTION 'ent_bts_credit : journal en ajout seul (modification et suppression interdites)' USING ERRCODE = '23514';
    END IF;
    SELECT credits, referentiel_id INTO v_credits, v_ref FROM public.ent_bts_epreuve WHERE etablissement_id = NEW.etablissement_id AND id = NEW.epreuve_id;
    IF v_ref IS DISTINCT FROM NEW.referentiel_id THEN
        RAISE EXCEPTION 'ent_bts_credit : épreuve d''un autre référentiel' USING ERRCODE = '23514';
    END IF;
    IF NEW.acquis AND NEW.credits <> v_credits THEN
        RAISE EXCEPTION 'ent_bts_credit : les crédits sont ceux du référentiel (%), jamais saisis', v_credits USING ERRCODE = '23514';
    END IF;
    SELECT COALESCE(MAX(version), 0) INTO v_prec FROM public.ent_bts_credit
     WHERE etablissement_id = NEW.etablissement_id AND eleve_id = NEW.eleve_id AND epreuve_id = NEW.epreuve_id;
    IF NEW.version <> v_prec + 1 THEN
        RAISE EXCEPTION 'ent_bts_credit : la version monte d''un cran' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_bts_credit_garde_trg ON public.ent_bts_credit;
CREATE TRIGGER ent_bts_credit_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_bts_credit
    FOR EACH ROW EXECUTE FUNCTION public.ent_bts_credit_garde();

CREATE TABLE IF NOT EXISTS public.ent_bts_attestation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    referentiel_id UUID NOT NULL,
    conseil_classe_id UUID,
    conseil_consulte_le DATE NOT NULL,
    total_credits SMALLINT NOT NULL CHECK (total_credits BETWEEN 0 AND 120),
    objet_id UUID NOT NULL,
    empreinte TEXT NOT NULL CHECK (empreinte ~ '^[0-9a-f]{64}$'),
    delivree_par UUID NOT NULL,
    delivree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    remplace_id UUID,
    CONSTRAINT ent_bts_attestation_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_bts_attestation_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_bts_attestation_referentiel_fk FOREIGN KEY (etablissement_id, referentiel_id)
        REFERENCES public.ent_bts_referentiel (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_bts_attestation_objet_fk FOREIGN KEY (etablissement_id, objet_id)
        REFERENCES public.ent_objet (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_bts_attestation_remplace_fk FOREIGN KEY (etablissement_id, remplace_id)
        REFERENCES public.ent_bts_attestation (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_bts_attestation_conseil_fk FOREIGN KEY (conseil_classe_id) REFERENCES public.ent_conseil_classe (id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_bts_attestation_eleve_idx ON public.ent_bts_attestation (etablissement_id, eleve_id, delivree_le);

CREATE TABLE IF NOT EXISTS public.ent_bts_attestation_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    attestation_id UUID NOT NULL,
    epreuve_id UUID NOT NULL,
    unite_code TEXT NOT NULL,
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 200),
    coefficient NUMERIC(4, 2) NOT NULL CHECK (coefficient > 0),
    credits SMALLINT NOT NULL CHECK (credits BETWEEN 0 AND 120),
    fondement TEXT NOT NULL CHECK (fondement IN ('unite_validee', 'benefice', 'diplome')),
    CONSTRAINT ent_bts_attestation_ligne_uq UNIQUE (etablissement_id, attestation_id, epreuve_id),
    CONSTRAINT ent_bts_attestation_ligne_attestation_fk FOREIGN KEY (etablissement_id, attestation_id)
        REFERENCES public.ent_bts_attestation (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_bts_attestation_ligne_epreuve_fk FOREIGN KEY (etablissement_id, epreuve_id)
        REFERENCES public.ent_bts_epreuve (etablissement_id, id) ON DELETE RESTRICT
);

CREATE OR REPLACE FUNCTION public.ent_bts_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION '% : ajout seul (modification et suppression interdites)', TG_TABLE_NAME USING ERRCODE = '23514';
END;
$$;
DROP TRIGGER IF EXISTS ent_bts_attestation_garde_trg ON public.ent_bts_attestation;
CREATE TRIGGER ent_bts_attestation_garde_trg BEFORE UPDATE OR DELETE ON public.ent_bts_attestation
    FOR EACH ROW EXECUTE FUNCTION public.ent_bts_ajout_seul();
DROP TRIGGER IF EXISTS ent_bts_attestation_ligne_garde_trg ON public.ent_bts_attestation_ligne;
CREATE TRIGGER ent_bts_attestation_ligne_garde_trg BEFORE UPDATE OR DELETE ON public.ent_bts_attestation_ligne
    FOR EACH ROW EXECUTE FUNCTION public.ent_bts_ajout_seul();

-- ───────────────────────────── 6. Objets existants ─────────────────────────────
-- Préparation Cyclades (EX12) : le BTS devient un examen connu. On retire tout CHECK qui borne `examen` (nom réel lu dans le
-- catalogue : 2771 ne le recrée pas au rejeu) puis on pose le CHECK élargi.
DO $$
DECLARE
    c RECORD;
BEGIN
    FOR c IN SELECT conname FROM pg_constraint
              WHERE conrelid = 'public.ent_exa_inscription'::regclass AND contype = 'c'
                AND pg_get_constraintdef(oid) LIKE '%examen%' AND pg_get_constraintdef(oid) LIKE '%bac_pro%'
                AND conname <> 'ent_exa_inscription_examen_chk' LOOP
        EXECUTE format('ALTER TABLE public.ent_exa_inscription DROP CONSTRAINT %I', c.conname);
    END LOOP;
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_exa_inscription_examen_chk' AND conrelid = 'public.ent_exa_inscription'::regclass) THEN
        ALTER TABLE public.ent_exa_inscription ADD CONSTRAINT ent_exa_inscription_examen_chk
            CHECK (examen IN ('dnb', 'bac_general', 'bac_techno', 'bac_pro', 'cap', 'eam', 'bts', 'autre'));
    END IF;
END
$$;

-- Le stage de section de technicien supérieur devient un dispositif du socle 39 (contrôles en lecture seulement, PBA3-b).
INSERT INTO ref_stage_dispositif (code, libelle, ordre, observation_seule, regime_at, allocation, texte_source) VALUES
    ('stage_sts', 'Stage de section de technicien supérieur (BTS)', 60, false, true, true,
     'C. éduc. D643-4, D643-25, L124-1 à L124-20 : convention, gratification au-delà de 2 mois')
ON CONFLICT (code) DO NOTHING;

SELECT ent_rls_poser(ARRAY[
    'ent_bts_referentiel', 'ent_bts_epreuve', 'ent_bts_stage_exigence', 'ent_bts_classe', 'ent_bts_habilitation', 'ent_bts_candidat',
    'ent_bts_mode', 'ent_bts_benefice', 'ent_bts_ccf_lien', 'ent_bts_exa_epreuve', 'ent_bts_credit', 'ent_bts_attestation', 'ent_bts_attestation_ligne']);
