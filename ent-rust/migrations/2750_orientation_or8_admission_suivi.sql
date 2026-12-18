-- 2750 — Socle 37 orientation, lot OR8 « admission, élèves sans solution, réorientation »
-- (`37_ORIENTATION.md` §11.4, §10.5, §12 ; ORI-257 à 262, ORI-300 à 303, ORI-320 à 322, R-OR17, R-OR23, R-OR26).
--
-- 1. `ent_ori_admission` : état d'admission déclaré par l'élève (accepté, en attente, sans proposition, démission) et « vœux confirmés ».
-- 2. `ent_ori_suivi` + `ent_ori_suivi_action` : suivi d'un élève **sans solution**, calculé à la date de contrôle paramétrée puis **clos par une
--    personne avec un motif codé** (R-OR26) ; actions datées en ajout seul.
-- 3. `ent_ori_reorientation` : demande de réorientation, instruction par l'équipe, décision de la direction (le socle 23 décide de la procédure).
-- Additive et rejouable ; fonctions à `search_path` fixé ; RLS par `ent_rls_poser` ; aucune colonne JSON.

CREATE TABLE IF NOT EXISTS public.ent_ori_admission (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    annee_id UUID NOT NULL,
    etat TEXT CHECK (etat IS NULL OR etat IN ('accepte', 'en_attente', 'sans_proposition', 'demission')),
    voeux_confirmes_le DATE,
    declare_par UUID NOT NULL,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, eleve_id, annee_id),
    CONSTRAINT ent_ori_admission_annee_fk FOREIGN KEY (etablissement_id, annee_id)
        REFERENCES public.ent_annee_scolaire (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ori_admission_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_ori_suivi (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    annee_id UUID NOT NULL,
    origine TEXT NOT NULL CHECK (origine IN ('affelnet', 'parcoursup')),
    etat TEXT NOT NULL DEFAULT 'ouvert' CHECK (etat IN ('ouvert', 'clos')),
    responsable_user_id UUID,
    ouvert_par UUID NOT NULL,
    ouvert_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    clos_par UUID,
    clos_le TIMESTAMPTZ,
    clos_motif TEXT CHECK (clos_motif IS NULL OR clos_motif IN ('inscrit_lycee', 'apprentissage', 'emploi', 'depart_hors_academie', 'injoignable_signale', 'autre_solution')),
    clos_precision TEXT CHECK (clos_precision IS NULL OR char_length(btrim(clos_precision)) BETWEEN 1 AND 500),
    CONSTRAINT ent_ori_suivi_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ori_suivi_clos_chk CHECK ((etat = 'clos') = (clos_le IS NOT NULL AND clos_par IS NOT NULL AND clos_motif IS NOT NULL)),
    CONSTRAINT ent_ori_suivi_annee_fk FOREIGN KEY (etablissement_id, annee_id)
        REFERENCES public.ent_annee_scolaire (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ori_suivi_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_ori_suivi_ouvert_uq ON public.ent_ori_suivi (etablissement_id, eleve_id, annee_id, origine) WHERE etat = 'ouvert';

CREATE TABLE IF NOT EXISTS public.ent_ori_suivi_action (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    suivi_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('appel', 'rendez_vous', 'commission', 'cio', 'autre')),
    le DATE NOT NULL,
    note TEXT CHECK (note IS NULL OR char_length(btrim(note)) BETWEEN 1 AND 500),
    par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ori_suivi_action_suivi_fk FOREIGN KEY (etablissement_id, suivi_id)
        REFERENCES public.ent_ori_suivi (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_ori_suivi_action_suivi_idx ON public.ent_ori_suivi_action (etablissement_id, suivi_id, le);

CREATE TABLE IF NOT EXISTS public.ent_ori_reorientation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    annee_id UUID NOT NULL,
    demande_par UUID NOT NULL,
    demande_origine TEXT NOT NULL CHECK (demande_origine IN ('famille', 'personnel')),
    motif TEXT NOT NULL CHECK (char_length(btrim(motif)) BETWEEN 1 AND 500),
    etat TEXT NOT NULL DEFAULT 'demandee' CHECK (etat IN ('demandee', 'instruite', 'procedure_ouverte', 'refusee', 'abandonnee')),
    avis_equipe TEXT CHECK (avis_equipe IS NULL OR char_length(btrim(avis_equipe)) BETWEEN 1 AND 1500),
    instruit_par UUID,
    decide_par UUID,
    decide_le TIMESTAMPTZ,
    decision_motif TEXT CHECK (decision_motif IS NULL OR char_length(btrim(decision_motif)) BETWEEN 1 AND 500),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ori_reorientation_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ori_reorientation_instruite_chk CHECK (etat = 'demandee' OR etat = 'abandonnee' OR avis_equipe IS NOT NULL),
    CONSTRAINT ent_ori_reorientation_decision_chk CHECK ((etat IN ('procedure_ouverte', 'refusee', 'abandonnee')) = (decide_le IS NOT NULL AND decide_par IS NOT NULL)),
    CONSTRAINT ent_ori_reorientation_refus_chk CHECK (etat <> 'refusee' OR decision_motif IS NOT NULL),
    CONSTRAINT ent_ori_reorientation_annee_fk FOREIGN KEY (etablissement_id, annee_id)
        REFERENCES public.ent_annee_scolaire (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ori_reorientation_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_ori_reorientation_eleve_idx ON public.ent_ori_reorientation (etablissement_id, eleve_id, cree_le DESC);

-- Admission : aucune suppression ; élève et année figés.
CREATE OR REPLACE FUNCTION public.ent_ori_admission_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_ori_admission : une déclaration ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id OR NEW.annee_id IS DISTINCT FROM OLD.annee_id THEN
        RAISE EXCEPTION 'ent_ori_admission : élève et année ne changent pas' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_ori_admission_garde_trg ON public.ent_ori_admission;
CREATE TRIGGER ent_ori_admission_garde_trg BEFORE UPDATE OR DELETE ON public.ent_ori_admission
    FOR EACH ROW EXECUTE FUNCTION public.ent_ori_admission_garde();

-- Suivi : aucune suppression ; identité figée ; un suivi clos est définitif (R-OR26 : clos par une personne, avec un motif codé).
CREATE OR REPLACE FUNCTION public.ent_ori_suivi_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_ori_suivi : un suivi ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id
       OR NEW.annee_id IS DISTINCT FROM OLD.annee_id OR NEW.origine IS DISTINCT FROM OLD.origine OR NEW.ouvert_par IS DISTINCT FROM OLD.ouvert_par
       OR NEW.ouvert_le IS DISTINCT FROM OLD.ouvert_le THEN
        RAISE EXCEPTION 'ent_ori_suivi : élève, année, origine et ouverture ne changent pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.etat = 'clos' THEN
        RAISE EXCEPTION 'ent_ori_suivi : un suivi clos ne se modifie plus' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_ori_suivi_garde_trg ON public.ent_ori_suivi;
CREATE TRIGGER ent_ori_suivi_garde_trg BEFORE UPDATE OR DELETE ON public.ent_ori_suivi
    FOR EACH ROW EXECUTE FUNCTION public.ent_ori_suivi_garde();

-- Actions de suivi : ajout seul, sur un suivi ouvert.
CREATE OR REPLACE FUNCTION public.ent_ori_suivi_action_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_etat TEXT;
BEGIN
    IF TG_OP <> 'INSERT' THEN
        RAISE EXCEPTION 'ent_ori_suivi_action : une action est en ajout seul' USING ERRCODE = '23514';
    END IF;
    SELECT s.etat INTO v_etat FROM public.ent_ori_suivi s WHERE s.etablissement_id = NEW.etablissement_id AND s.id = NEW.suivi_id;
    IF v_etat IS DISTINCT FROM 'ouvert' THEN
        RAISE EXCEPTION 'ent_ori_suivi_action : le suivi n''est plus ouvert' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_ori_suivi_action_garde_trg ON public.ent_ori_suivi_action;
CREATE TRIGGER ent_ori_suivi_action_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_ori_suivi_action
    FOR EACH ROW EXECUTE FUNCTION public.ent_ori_suivi_action_garde();

-- Réorientation : demande, élève et motif figés ; demandée → instruite → décidée ; une décision est définitive ; aucune suppression.
CREATE OR REPLACE FUNCTION public.ent_ori_reorientation_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_ori_reorientation : une demande ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id
       OR NEW.annee_id IS DISTINCT FROM OLD.annee_id OR NEW.demande_par IS DISTINCT FROM OLD.demande_par
       OR NEW.demande_origine IS DISTINCT FROM OLD.demande_origine OR NEW.motif IS DISTINCT FROM OLD.motif OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'ent_ori_reorientation : élève, demandeur et motif ne changent pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.etat IN ('procedure_ouverte', 'refusee', 'abandonnee') THEN
        RAISE EXCEPTION 'ent_ori_reorientation : une demande décidée ne se modifie plus' USING ERRCODE = '23514';
    END IF;
    IF NEW.etat IS DISTINCT FROM OLD.etat AND NOT (
           (OLD.etat = 'demandee' AND NEW.etat IN ('instruite', 'abandonnee'))
        OR (OLD.etat = 'instruite' AND NEW.etat IN ('procedure_ouverte', 'refusee', 'abandonnee'))) THEN
        RAISE EXCEPTION 'ent_ori_reorientation : passage d''état interdit (% vers %)', OLD.etat, NEW.etat USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_ori_reorientation_garde_trg ON public.ent_ori_reorientation;
CREATE TRIGGER ent_ori_reorientation_garde_trg BEFORE UPDATE OR DELETE ON public.ent_ori_reorientation
    FOR EACH ROW EXECUTE FUNCTION public.ent_ori_reorientation_garde();

SELECT public.ent_rls_poser(ARRAY['ent_ori_admission', 'ent_ori_suivi', 'ent_ori_suivi_action', 'ent_ori_reorientation']);
