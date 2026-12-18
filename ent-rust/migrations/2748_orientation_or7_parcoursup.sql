-- 2748 — Socle 37 orientation, lot OR7 « Parcoursup : vœux déclarés, fiche Avenir, avis du chef »
-- (`37_ORIENTATION.md` §11 ; ORI-240 à 255, R-OR17, R-OR18, R-OR19, R-OR12).
--
-- 1. `ent_ori_psup_voeu` : vœu déclaré **facultativement** par l'élève à son équipe (R-OR17) ; retirable.
-- 2. `ent_ori_fiche_avenir` + `ent_ori_fiche_avenir_valeur` : fiche Avenir préparée (brouillon → validée → reportée → figée), appréciations par
--    champ du référentiel annuel ; correction après report = nouvelle version avec motif et rappel de report.
-- 3. `ent_ori_avis_chef` : avis du chef d'établissement par vœu (valeur du référentiel annuel), proposé puis validé par la direction ; un avis dont
--    la valeur exige une relecture se valide un par un (R-OR18).
-- ScolIA prépare et trace le report, il ne transmet rien (R-OR12). Additive et rejouable ; fonctions à `search_path` fixé ; RLS ; aucune colonne JSON.

CREATE TABLE IF NOT EXISTS public.ent_ori_psup_voeu (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    annee_id UUID NOT NULL,
    type_formation TEXT NOT NULL CHECK (type_formation IN ('licence', 'but', 'bts', 'cpge', 'ecole', 'apprentissage', 'autre')),
    formation_libelle TEXT NOT NULL CHECK (char_length(btrim(formation_libelle)) BETWEEN 1 AND 200),
    etablissement_libelle TEXT CHECK (etablissement_libelle IS NULL OR char_length(btrim(etablissement_libelle)) BETWEEN 1 AND 200),
    declare_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_le TIMESTAMPTZ,
    CONSTRAINT ent_ori_psup_voeu_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ori_psup_voeu_annee_fk FOREIGN KEY (etablissement_id, annee_id)
        REFERENCES public.ent_annee_scolaire (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ori_psup_voeu_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_ori_psup_voeu_eleve_idx ON public.ent_ori_psup_voeu (etablissement_id, eleve_id, annee_id);

CREATE TABLE IF NOT EXISTS public.ent_ori_fiche_avenir (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    annee_id UUID NOT NULL,
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    etat TEXT NOT NULL DEFAULT 'brouillon' CHECK (etat IN ('brouillon', 'validee', 'reportee', 'figee')),
    validee_par UUID,
    validee_le TIMESTAMPTZ,
    reportee_par UUID,
    reportee_le TIMESTAMPTZ,
    figee_le TIMESTAMPTZ,
    a_reporter_de_nouveau BOOLEAN NOT NULL DEFAULT false,
    motif_correction TEXT CHECK (motif_correction IS NULL OR char_length(btrim(motif_correction)) BETWEEN 1 AND 500),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ori_fiche_avenir_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ori_fiche_avenir_eleve_uq UNIQUE (etablissement_id, eleve_id, annee_id),
    CONSTRAINT ent_ori_fiche_avenir_validee_chk CHECK (etat = 'brouillon' OR (validee_le IS NOT NULL AND validee_par IS NOT NULL) OR version > 1),
    CONSTRAINT ent_ori_fiche_avenir_annee_fk FOREIGN KEY (etablissement_id, annee_id)
        REFERENCES public.ent_annee_scolaire (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ori_fiche_avenir_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_ori_fiche_avenir_valeur (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fiche_id UUID NOT NULL,
    champ_id UUID NOT NULL,
    version INTEGER NOT NULL CHECK (version >= 1),
    texte TEXT NOT NULL CHECK (char_length(btrim(texte)) BETWEEN 1 AND 4000),
    auteur_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ori_fiche_avenir_valeur_uq UNIQUE (etablissement_id, fiche_id, champ_id, version),
    CONSTRAINT ent_ori_fiche_avenir_valeur_fiche_fk FOREIGN KEY (etablissement_id, fiche_id)
        REFERENCES public.ent_ori_fiche_avenir (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ori_fiche_avenir_valeur_champ_fk FOREIGN KEY (etablissement_id, champ_id)
        REFERENCES public.ent_ori_fiche_avenir_champ (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_ori_avis_chef (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    annee_id UUID NOT NULL,
    psup_voeu_id UUID NOT NULL,
    avis_valeur_id UUID NOT NULL,
    etat TEXT NOT NULL DEFAULT 'brouillon' CHECK (etat IN ('brouillon', 'valide')),
    propose_par UUID NOT NULL,
    valide_par UUID,
    valide_le TIMESTAMPTZ,
    relu_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ori_avis_chef_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ori_avis_chef_voeu_uq UNIQUE (etablissement_id, psup_voeu_id),
    CONSTRAINT ent_ori_avis_chef_valide_chk CHECK ((etat = 'valide') = (valide_le IS NOT NULL AND valide_par IS NOT NULL)),
    CONSTRAINT ent_ori_avis_chef_voeu_fk FOREIGN KEY (etablissement_id, psup_voeu_id)
        REFERENCES public.ent_ori_psup_voeu (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ori_avis_chef_valeur_fk FOREIGN KEY (etablissement_id, avis_valeur_id)
        REFERENCES public.ent_ori_avis_chef_valeur (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ori_avis_chef_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);

-- Garde des vœux : aucune suppression ; seul le retrait (une fois) se pose.
CREATE OR REPLACE FUNCTION public.ent_ori_psup_voeu_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_ori_psup_voeu : un vœu se retire, il ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id
       OR NEW.annee_id IS DISTINCT FROM OLD.annee_id OR NEW.type_formation IS DISTINCT FROM OLD.type_formation
       OR NEW.formation_libelle IS DISTINCT FROM OLD.formation_libelle OR NEW.etablissement_libelle IS DISTINCT FROM OLD.etablissement_libelle
       OR NEW.declare_par IS DISTINCT FROM OLD.declare_par OR NEW.cree_le IS DISTINCT FROM OLD.cree_le OR OLD.retire_le IS NOT NULL THEN
        RAISE EXCEPTION 'ent_ori_psup_voeu : un vœu ne se modifie pas (retirez et recréez)' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_ori_psup_voeu_garde_trg ON public.ent_ori_psup_voeu;
CREATE TRIGGER ent_ori_psup_voeu_garde_trg BEFORE UPDATE OR DELETE ON public.ent_ori_psup_voeu
    FOR EACH ROW EXECUTE FUNCTION public.ent_ori_psup_voeu_garde();

-- Garde de la fiche : élève et année figés ; aucune suppression ; l'état avance brouillon → validée → reportée → figée (la validée peut aussi
-- être figée) ; une fiche figée ne bouge plus ; revenir à brouillon n'est permis que par une correction (version + 1).
CREATE OR REPLACE FUNCTION public.ent_ori_fiche_avenir_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_ori_fiche_avenir : une fiche ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id
       OR NEW.annee_id IS DISTINCT FROM OLD.annee_id OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'ent_ori_fiche_avenir : élève et année ne changent pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.etat = 'figee' THEN
        RAISE EXCEPTION 'ent_ori_fiche_avenir : une fiche figée ne se modifie plus' USING ERRCODE = '23514';
    END IF;
    IF NEW.version < OLD.version OR NEW.version > OLD.version + 1 THEN
        RAISE EXCEPTION 'ent_ori_fiche_avenir : la version ne fait qu''avancer d''un cran' USING ERRCODE = '23514';
    END IF;
    IF NEW.etat IS DISTINCT FROM OLD.etat AND NOT (
           (OLD.etat = 'brouillon' AND NEW.etat = 'validee')
        OR (OLD.etat = 'validee' AND NEW.etat IN ('reportee', 'figee', 'brouillon'))
        OR (OLD.etat = 'reportee' AND NEW.etat IN ('figee', 'brouillon'))) THEN
        RAISE EXCEPTION 'ent_ori_fiche_avenir : passage d''état interdit (% vers %)', OLD.etat, NEW.etat USING ERRCODE = '23514';
    END IF;
    IF NEW.etat = 'brouillon' AND OLD.etat <> 'brouillon' AND NEW.version <> OLD.version + 1 THEN
        RAISE EXCEPTION 'ent_ori_fiche_avenir : rouvrir une fiche crée une nouvelle version' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_ori_fiche_avenir_garde_trg ON public.ent_ori_fiche_avenir;
CREATE TRIGGER ent_ori_fiche_avenir_garde_trg BEFORE UPDATE OR DELETE ON public.ent_ori_fiche_avenir
    FOR EACH ROW EXECUTE FUNCTION public.ent_ori_fiche_avenir_garde();

-- Garde des valeurs : écriture seulement sur une fiche en brouillon et pour sa version courante ; aucune suppression.
CREATE OR REPLACE FUNCTION public.ent_ori_fiche_avenir_valeur_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_etat TEXT;
    v_version INTEGER;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_ori_fiche_avenir_valeur : une appréciation ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'UPDATE' AND (NEW.fiche_id IS DISTINCT FROM OLD.fiche_id OR NEW.champ_id IS DISTINCT FROM OLD.champ_id OR NEW.version IS DISTINCT FROM OLD.version) THEN
        RAISE EXCEPTION 'ent_ori_fiche_avenir_valeur : fiche, champ et version ne changent pas' USING ERRCODE = '23514';
    END IF;
    SELECT f.etat, f.version INTO v_etat, v_version FROM public.ent_ori_fiche_avenir f WHERE f.etablissement_id = NEW.etablissement_id AND f.id = NEW.fiche_id;
    IF v_etat IS DISTINCT FROM 'brouillon' OR v_version IS DISTINCT FROM NEW.version THEN
        RAISE EXCEPTION 'ent_ori_fiche_avenir_valeur : la fiche n''est pas en brouillon pour cette version' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_ori_fiche_avenir_valeur_garde_trg ON public.ent_ori_fiche_avenir_valeur;
CREATE TRIGGER ent_ori_fiche_avenir_valeur_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_ori_fiche_avenir_valeur
    FOR EACH ROW EXECUTE FUNCTION public.ent_ori_fiche_avenir_valeur_garde();

-- Garde de l'avis du chef : vœu et élève figés ; aucune suppression ; un avis validé est définitif ; la valeur ne change qu'en brouillon ;
-- une valeur qui exige une relecture ne se valide qu'après relecture (R-OR18).
CREATE OR REPLACE FUNCTION public.ent_ori_avis_chef_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_relire BOOLEAN;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_ori_avis_chef : un avis ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id
       OR NEW.annee_id IS DISTINCT FROM OLD.annee_id OR NEW.psup_voeu_id IS DISTINCT FROM OLD.psup_voeu_id OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'ent_ori_avis_chef : élève, vœu et année ne changent pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.etat = 'valide' THEN
        RAISE EXCEPTION 'ent_ori_avis_chef : un avis validé est définitif' USING ERRCODE = '23514';
    END IF;
    IF NEW.etat = 'valide' THEN
        SELECT v.exige_relecture INTO v_relire FROM public.ent_ori_avis_chef_valeur v WHERE v.etablissement_id = NEW.etablissement_id AND v.id = NEW.avis_valeur_id;
        IF COALESCE(v_relire, false) AND NEW.relu_le IS NULL THEN
            RAISE EXCEPTION 'ent_ori_avis_chef : cet avis exige une relecture avant validation' USING ERRCODE = '23514';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_ori_avis_chef_garde_trg ON public.ent_ori_avis_chef;
CREATE TRIGGER ent_ori_avis_chef_garde_trg BEFORE UPDATE OR DELETE ON public.ent_ori_avis_chef
    FOR EACH ROW EXECUTE FUNCTION public.ent_ori_avis_chef_garde();

SELECT public.ent_rls_poser(ARRAY['ent_ori_psup_voeu', 'ent_ori_fiche_avenir', 'ent_ori_fiche_avenir_valeur', 'ent_ori_avis_chef']);
