-- 2740 — Socle 37 orientation, lot OR1 « paramètres, calendrier daté, types d'activité, catalogue des formations »
-- (`37_ORIENTATION.md` §23, §24 ; ORI-100 à 109, RG-O13, D-023). Tables préfixées `ent_ori_` (convention du dépôt).
--
-- 1. `ent_ori_parametre_annee` : réglages de l'année (demi-journées prévues par défaut, dates de contrôle des élèves sans solution).
-- 2. `ent_ori_calendrier_date` : dates Affelnet et Parcoursup **datées et sourcées** ; une date corrigée est une nouvelle ligne.
-- 3. `ent_ori_type_activite` : forum, intervention, visite, immersion, mini-stage, salon… (chargés, archivables).
-- 4. `ent_ori_formation_cible` : catalogue des formations visées (code BCN, UAI, statut, destination du socle 23 si connue).
-- 5. `ent_ori_fiche_avenir_champ` et `ent_ori_avis_chef_valeur` : référentiels **annuels chargés** (RG-O13) ; rien n'est codé de mémoire.
-- Additive et rejouable ; fonctions à `search_path` fixé ; RLS par `ent_rls_poser` ; aucune colonne JSON.

CREATE TABLE IF NOT EXISTS public.ent_ori_parametre_annee (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    demi_journees_prevues_defaut SMALLINT NOT NULL DEFAULT 4 CHECK (demi_journees_prevues_defaut BETWEEN 0 AND 40),
    date_controle_sans_solution DATE,
    date_cloture_suivi DATE,
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    modifie_par UUID,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, annee_id),
    CONSTRAINT ent_ori_parametre_annee_fk FOREIGN KEY (etablissement_id, annee_id)
        REFERENCES public.ent_annee_scolaire (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ori_parametre_annee_dates_chk CHECK (date_cloture_suivi IS NULL OR date_controle_sans_solution IS NULL
                                                        OR date_cloture_suivi >= date_controle_sans_solution)
);

CREATE TABLE IF NOT EXISTS public.ent_ori_calendrier_date (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('affelnet_famille_debut', 'affelnet_famille_fin', 'affelnet_etab_debut', 'affelnet_etab_fin',
        'affelnet_resultats', 'affelnet_tour2_debut', 'affelnet_tour2_fin', 'inscription_accueil_limite', 'psup_voeux_debut', 'psup_voeux_fin',
        'psup_confirmation_fin', 'fiche_avenir_limite', 'fiche_avenir_consultable', 'psup_admission_debut', 'psup_admission_fin',
        'psup_complementaire_fin', 'rencontres_debut', 'rencontres_fin')),
    le DATE NOT NULL,
    heure TIME,
    source TEXT NOT NULL CHECK (char_length(btrim(source)) BETWEEN 1 AND 300),
    saisi_par UUID NOT NULL,
    saisi_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_le TIMESTAMPTZ,
    CONSTRAINT ent_ori_calendrier_date_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ori_calendrier_date_annee_fk FOREIGN KEY (etablissement_id, annee_id)
        REFERENCES public.ent_annee_scolaire (etablissement_id, id) ON DELETE RESTRICT
);
-- Une seule date en vigueur par nature et par année.
CREATE UNIQUE INDEX IF NOT EXISTS ent_ori_calendrier_date_vigueur_uq ON public.ent_ori_calendrier_date (etablissement_id, annee_id, nature) WHERE retire_le IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_ori_type_activite (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    code TEXT NOT NULL CHECK (code ~ '^[a-z][a-z0-9_]{1,39}$'),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120),
    compte_demi_journee BOOLEAN NOT NULL DEFAULT true,
    ordre SMALLINT NOT NULL DEFAULT 0 CHECK (ordre BETWEEN 0 AND 999),
    archive_le TIMESTAMPTZ,
    cree_par UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ori_type_activite_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ori_type_activite_code_uq UNIQUE (etablissement_id, code)
);

CREATE TABLE IF NOT EXISTS public.ent_ori_formation_cible (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 300),
    code_bcn TEXT CHECK (code_bcn IS NULL OR code_bcn ~ '^[A-Za-z0-9]{1,20}$'),
    uai TEXT CHECK (uai IS NULL OR uai ~ '^[0-9]{7}[A-Za-z]$'),
    etablissement_libelle TEXT NOT NULL CHECK (char_length(btrim(etablissement_libelle)) BETWEEN 1 AND 200),
    commune TEXT CHECK (commune IS NULL OR char_length(btrim(commune)) BETWEEN 1 AND 120),
    statut TEXT NOT NULL CHECK (statut IN ('public', 'prive_contrat', 'prive_hors_contrat', 'apprentissage', 'superieur', 'autre')),
    voie TEXT CHECK (voie IS NULL OR char_length(btrim(voie)) BETWEEN 1 AND 80),
    recrutement_particulier BOOLEAN NOT NULL DEFAULT false,
    archive_le TIMESTAMPTZ,
    cree_par UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ori_formation_cible_uq UNIQUE (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_ori_formation_cible_idx ON public.ent_ori_formation_cible (etablissement_id, libelle);

CREATE TABLE IF NOT EXISTS public.ent_ori_fiche_avenir_champ (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    code TEXT NOT NULL CHECK (code ~ '^[a-z][a-z0-9_]{1,39}$'),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 200),
    longueur_max SMALLINT NOT NULL CHECK (longueur_max BETWEEN 1 AND 4000),
    ordre SMALLINT NOT NULL DEFAULT 0 CHECK (ordre BETWEEN 0 AND 999),
    archive_le TIMESTAMPTZ,
    cree_par UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ori_fiche_avenir_champ_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ori_fiche_avenir_champ_code_uq UNIQUE (etablissement_id, annee_id, code),
    CONSTRAINT ent_ori_fiche_avenir_champ_annee_fk FOREIGN KEY (etablissement_id, annee_id)
        REFERENCES public.ent_annee_scolaire (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_ori_avis_chef_valeur (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    code TEXT NOT NULL CHECK (code ~ '^[a-z][a-z0-9_]{1,39}$'),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120),
    rang SMALLINT NOT NULL CHECK (rang BETWEEN 1 AND 20),
    exige_relecture BOOLEAN NOT NULL DEFAULT false,
    archive_le TIMESTAMPTZ,
    cree_par UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ori_avis_chef_valeur_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ori_avis_chef_valeur_code_uq UNIQUE (etablissement_id, annee_id, code),
    CONSTRAINT ent_ori_avis_chef_valeur_annee_fk FOREIGN KEY (etablissement_id, annee_id)
        REFERENCES public.ent_annee_scolaire (etablissement_id, id) ON DELETE RESTRICT
);

-- Gardes : un référentiel s'archive, il ne se supprime pas ; un code ne change pas.
CREATE OR REPLACE FUNCTION public.ent_ori_ref_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' OR NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.cree_le IS DISTINCT FROM OLD.cree_le
       OR (to_jsonb(NEW) ? 'code' AND to_jsonb(NEW)->>'code' IS DISTINCT FROM to_jsonb(OLD)->>'code') THEN
        RAISE EXCEPTION '% : un référentiel d''orientation s''archive, il ne se supprime ni ne change de code', TG_TABLE_NAME USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_ori_type_activite_garde_trg ON public.ent_ori_type_activite;
CREATE TRIGGER ent_ori_type_activite_garde_trg BEFORE UPDATE OR DELETE ON public.ent_ori_type_activite FOR EACH ROW EXECUTE FUNCTION public.ent_ori_ref_garde();
DROP TRIGGER IF EXISTS ent_ori_formation_cible_garde_trg ON public.ent_ori_formation_cible;
CREATE TRIGGER ent_ori_formation_cible_garde_trg BEFORE UPDATE OR DELETE ON public.ent_ori_formation_cible FOR EACH ROW EXECUTE FUNCTION public.ent_ori_ref_garde();
DROP TRIGGER IF EXISTS ent_ori_fiche_avenir_champ_garde_trg ON public.ent_ori_fiche_avenir_champ;
CREATE TRIGGER ent_ori_fiche_avenir_champ_garde_trg BEFORE UPDATE OR DELETE ON public.ent_ori_fiche_avenir_champ FOR EACH ROW EXECUTE FUNCTION public.ent_ori_ref_garde();
DROP TRIGGER IF EXISTS ent_ori_avis_chef_valeur_garde_trg ON public.ent_ori_avis_chef_valeur;
CREATE TRIGGER ent_ori_avis_chef_valeur_garde_trg BEFORE UPDATE OR DELETE ON public.ent_ori_avis_chef_valeur FOR EACH ROW EXECUTE FUNCTION public.ent_ori_ref_garde();

CREATE OR REPLACE FUNCTION public.ent_ori_calendrier_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' OR OLD.retire_le IS NOT NULL
       OR NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.annee_id IS DISTINCT FROM OLD.annee_id OR NEW.nature IS DISTINCT FROM OLD.nature
       OR NEW.le IS DISTINCT FROM OLD.le OR NEW.heure IS DISTINCT FROM OLD.heure OR NEW.source IS DISTINCT FROM OLD.source
       OR NEW.saisi_par IS DISTINCT FROM OLD.saisi_par OR NEW.saisi_le IS DISTINCT FROM OLD.saisi_le THEN
        RAISE EXCEPTION 'ent_ori_calendrier_date : seul le retrait s''écrit, une fois (la date corrigée est une nouvelle ligne)' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_ori_calendrier_garde_trg ON public.ent_ori_calendrier_date;
CREATE TRIGGER ent_ori_calendrier_garde_trg BEFORE UPDATE OR DELETE ON public.ent_ori_calendrier_date
    FOR EACH ROW EXECUTE FUNCTION public.ent_ori_calendrier_garde();

SELECT public.ent_rls_poser(ARRAY['ent_ori_parametre_annee', 'ent_ori_calendrier_date', 'ent_ori_type_activite', 'ent_ori_formation_cible',
                                  'ent_ori_fiche_avenir_champ', 'ent_ori_avis_chef_valeur']);
