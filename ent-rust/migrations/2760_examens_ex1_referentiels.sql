-- 2760 — Socle 38 examens, lot EX1 « référentiels, calendrier daté, règles d'établissement » (`38_EXAMENS.md` §20.1, §24, §26.3).
--
-- 1. `ent_exa_mesure_ref` : les mesures d'aménagement d'examen d'un établissement (code du catalogue d'accompagnement,
--    famille, unité du paramètre). Aucun diagnostic ni texte médical (R-EX11) ; un code se retire (archivage), il ne se supprime pas.
-- 2. `ent_exa_calendrier_date` : les dates nationales de l'année, **datées et sourcées** (R-EX2).
-- 3. `ent_exa_regle` : une ligne par établissement (retardataires, correction de ses élèves, anonymat, gel des sujets,
--    simulation du DNB pour les familles, copie des convocations au parent d'un majeur) ; préréglages S38-01 à S38-07.
-- 4. `ent_exa_certification_ref` : les certifications (Pix, ASSR, ASNS, PSC1, libres).
-- Additive et rejouable ; fonctions à `search_path` fixé ; RLS par `ent_rls_poser` ; aucune colonne JSON.

CREATE TABLE IF NOT EXISTS public.ent_exa_mesure_ref (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    code TEXT NOT NULL CHECK (code ~ '^[a-z][a-z0-9_]{1,39}$'),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120),
    famille TEXT NOT NULL CHECK (famille IN ('temps', 'salle', 'personne', 'materiel', 'sujet', 'autre')),
    parametre_unite TEXT NOT NULL CHECK (parametre_unite IN ('minutes', 'fraction', 'aucun')),
    ordre SMALLINT NOT NULL DEFAULT 0 CHECK (ordre BETWEEN 0 AND 999),
    archive_le TIMESTAMPTZ,
    cree_par UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_mesure_ref_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_mesure_ref_code_uq UNIQUE (etablissement_id, code)
);

CREATE TABLE IF NOT EXISTS public.ent_exa_calendrier_date (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('inscription_limite', 'confirmation_limite', 'amenagement_limite', 'convocations_dispo',
                                            'resultats_dnb', 'resultats_bac', 'lsl_limite', 'eam', 'autre')),
    le DATE NOT NULL,
    heure TIME,
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 200),
    source TEXT NOT NULL CHECK (char_length(btrim(source)) BETWEEN 1 AND 300),
    saisi_par UUID NOT NULL,
    saisi_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_le TIMESTAMPTZ,
    CONSTRAINT ent_exa_calendrier_date_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_calendrier_date_annee_fk FOREIGN KEY (etablissement_id, annee_id)
        REFERENCES public.ent_annee_scolaire (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_exa_calendrier_date_annee_idx ON public.ent_exa_calendrier_date (etablissement_id, annee_id, le);

CREATE TABLE IF NOT EXISTS public.ent_exa_regle (
    etablissement_id UUID PRIMARY KEY CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    retard_admission_minutes SMALLINT NOT NULL DEFAULT 60 CHECK (retard_admission_minutes BETWEEN 0 AND 240),
    correction_propres_eleves BOOLEAN NOT NULL DEFAULT true,
    anonymat_defaut BOOLEAN NOT NULL DEFAULT false,
    gel_sujet_jours SMALLINT NOT NULL DEFAULT 2 CHECK (gel_sujet_jours BETWEEN 0 AND 30),
    simulation_dnb_familles BOOLEAN NOT NULL DEFAULT false,
    copie_convocation_majeur BOOLEAN NOT NULL DEFAULT true,
    rappel_signature_j1 SMALLINT NOT NULL DEFAULT 7 CHECK (rappel_signature_j1 BETWEEN 1 AND 60),
    rappel_signature_j2 SMALLINT NOT NULL DEFAULT 2 CHECK (rappel_signature_j2 BETWEEN 1 AND 60),
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    modifie_par UUID,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_regle_rappels_chk CHECK (rappel_signature_j1 > rappel_signature_j2)
);

CREATE TABLE IF NOT EXISTS public.ent_exa_certification_ref (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    code TEXT NOT NULL CHECK (code ~ '^[a-z][a-z0-9_]{1,39}$'),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120),
    nature TEXT NOT NULL CHECK (nature IN ('pix', 'assr1', 'assr2', 'asns', 'psc1', 'libre')),
    archive_le TIMESTAMPTZ,
    cree_par UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_certification_ref_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_certification_ref_code_uq UNIQUE (etablissement_id, code)
);

-- Gardes : un code ne change pas, une ligne ne se supprime pas (un référentiel s'archive) ; le calendrier se retire
-- (retire_le) sans se réécrire : la date corrigée est une nouvelle ligne (R-EX5 : aucun écrasement silencieux).
CREATE OR REPLACE FUNCTION public.ent_exa_ref_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' OR NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.code IS DISTINCT FROM OLD.code OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION '% : un référentiel d''examens s''archive, il ne se supprime ni ne change de code', TG_TABLE_NAME USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_mesure_ref_garde_trg ON public.ent_exa_mesure_ref;
CREATE TRIGGER ent_exa_mesure_ref_garde_trg BEFORE UPDATE OR DELETE ON public.ent_exa_mesure_ref
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_ref_garde();
DROP TRIGGER IF EXISTS ent_exa_certification_ref_garde_trg ON public.ent_exa_certification_ref;
CREATE TRIGGER ent_exa_certification_ref_garde_trg BEFORE UPDATE OR DELETE ON public.ent_exa_certification_ref
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_ref_garde();

CREATE OR REPLACE FUNCTION public.ent_exa_calendrier_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' OR OLD.retire_le IS NOT NULL
       OR NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.annee_id IS DISTINCT FROM OLD.annee_id OR NEW.nature IS DISTINCT FROM OLD.nature
       OR NEW.le IS DISTINCT FROM OLD.le OR NEW.heure IS DISTINCT FROM OLD.heure
       OR NEW.libelle IS DISTINCT FROM OLD.libelle OR NEW.source IS DISTINCT FROM OLD.source
       OR NEW.saisi_par IS DISTINCT FROM OLD.saisi_par OR NEW.saisi_le IS DISTINCT FROM OLD.saisi_le THEN
        RAISE EXCEPTION 'ent_exa_calendrier_date : seul le retrait s''écrit, une fois (la date corrigée est une nouvelle ligne)' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_calendrier_garde_trg ON public.ent_exa_calendrier_date;
CREATE TRIGGER ent_exa_calendrier_garde_trg BEFORE UPDATE OR DELETE ON public.ent_exa_calendrier_date
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_calendrier_garde();

CREATE OR REPLACE FUNCTION public.ent_exa_regle_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id THEN
        RAISE EXCEPTION 'ent_exa_regle : la ligne de l''établissement ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_regle_garde_trg ON public.ent_exa_regle;
CREATE TRIGGER ent_exa_regle_garde_trg BEFORE UPDATE OR DELETE ON public.ent_exa_regle
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_regle_garde();

SELECT public.ent_rls_poser(ARRAY['ent_exa_mesure_ref', 'ent_exa_calendrier_date', 'ent_exa_regle', 'ent_exa_certification_ref']);
