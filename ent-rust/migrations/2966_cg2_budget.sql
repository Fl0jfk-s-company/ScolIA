-- 2966 — Socle 48 (comptabilité), lot CG2 : budget en versions (`48_COMPTABILITE.md` §10 et §21.2). Brouillon de travail → proposé → voté
-- (date, instance, référence de la délibération) ; une version votée est figée ; une décision modificative est une nouvelle version
-- (« rectificatif ») qui part de la version votée. Une seule version non votée à la fois par exercice. Ligne = (compte de charge ou de
-- produit) × montant ; aucune donnée nominative. Additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_cg_budget (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    exercice_id UUID NOT NULL,
    version INTEGER NOT NULL CHECK (version >= 1),
    nature TEXT NOT NULL CHECK (nature IN ('initial', 'rectificatif')),
    etat TEXT NOT NULL DEFAULT 'brouillon' CHECK (etat IN ('brouillon', 'propose', 'vote')),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 120),
    base_budget_id UUID,
    date_vote DATE,
    instance TEXT CHECK (instance IS NULL OR length(btrim(instance)) BETWEEN 1 AND 80),
    deliberation_ref TEXT CHECK (deliberation_ref IS NULL OR length(btrim(deliberation_ref)) BETWEEN 1 AND 80),
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    propose_par_user_id UUID REFERENCES public.ent_user (id),
    propose_le TIMESTAMPTZ,
    vote_par_user_id UUID REFERENCES public.ent_user (id),
    vote_le TIMESTAMPTZ,
    CONSTRAINT ent_cg_budget_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_budget_version_uq UNIQUE (etablissement_id, exercice_id, version),
    CONSTRAINT ent_cg_budget_exercice_fk FOREIGN KEY (etablissement_id, exercice_id)
        REFERENCES public.ent_cg_exercice (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_budget_base_fk FOREIGN KEY (etablissement_id, base_budget_id)
        REFERENCES public.ent_cg_budget (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_budget_vote_chk CHECK ((etat = 'vote') = (vote_le IS NOT NULL AND vote_par_user_id IS NOT NULL
        AND date_vote IS NOT NULL AND instance IS NOT NULL)),
    CONSTRAINT ent_cg_budget_propose_chk CHECK (etat = 'brouillon' OR (propose_le IS NOT NULL AND propose_par_user_id IS NOT NULL)),
    CONSTRAINT ent_cg_budget_nature_chk CHECK ((nature = 'initial') = (version = 1))
);
-- Une seule version en cours (brouillon ou proposée) par exercice.
CREATE UNIQUE INDEX IF NOT EXISTS ent_cg_budget_en_cours_uq ON public.ent_cg_budget (etablissement_id, exercice_id)
    WHERE etat IN ('brouillon', 'propose');

CREATE TABLE IF NOT EXISTS public.ent_cg_budget_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    budget_id UUID NOT NULL,
    compte_id UUID NOT NULL,
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes >= 0 AND montant_centimes <= 100000000000),
    commentaire TEXT CHECK (commentaire IS NULL OR length(commentaire) <= 300),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_budget_ligne_uq UNIQUE (etablissement_id, budget_id, compte_id),
    CONSTRAINT ent_cg_budget_ligne_budget_fk FOREIGN KEY (etablissement_id, budget_id)
        REFERENCES public.ent_cg_budget (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_budget_ligne_compte_fk FOREIGN KEY (etablissement_id, compte_id)
        REFERENCES public.ent_cg_compte (etablissement_id, id) ON DELETE RESTRICT
);

-- Gardes : lignes seulement tant que le budget est un brouillon, comptes de charge ou de produit (classes 6 et 7) de la même entité.
CREATE OR REPLACE FUNCTION public.ent_trg_cg_budget_ligne_garde() RETURNS trigger AS $$
DECLARE
    v_ref RECORD;
    v_b RECORD;
    v_c RECORD;
BEGIN
    v_ref := CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END;
    SELECT b.etat, b.entite_id INTO v_b FROM public.ent_cg_budget b
     WHERE b.etablissement_id = v_ref.etablissement_id AND b.id = v_ref.budget_id;
    IF v_b.etat IS DISTINCT FROM 'brouillon' THEN
        RAISE EXCEPTION 'budget : version proposée ou votée, lignes immuables (décision modificative)';
    END IF;
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    IF TG_OP = 'UPDATE' AND (NEW.budget_id <> OLD.budget_id OR NEW.compte_id <> OLD.compte_id) THEN
        RAISE EXCEPTION 'budget : budget et compte d''une ligne ne changent pas';
    END IF;
    SELECT c.classe, c.entite_id, c.actif INTO v_c FROM public.ent_cg_compte c
     WHERE c.etablissement_id = NEW.etablissement_id AND c.id = NEW.compte_id;
    IF v_c.classe NOT IN (6, 7) THEN
        RAISE EXCEPTION 'budget : seuls les comptes de charge et de produit (classes 6 et 7) se budgètent';
    END IF;
    IF v_c.entite_id <> v_b.entite_id THEN
        RAISE EXCEPTION 'budget : compte d''une autre entité';
    END IF;
    IF TG_OP = 'INSERT' AND NOT v_c.actif THEN
        RAISE EXCEPTION 'budget : compte inactif';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_budget_ligne_garde ON public.ent_cg_budget_ligne;
CREATE TRIGGER ent_cg_budget_ligne_garde BEFORE INSERT OR UPDATE OR DELETE ON public.ent_cg_budget_ligne
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_budget_ligne_garde();

-- Garde du budget : transitions brouillon → proposé → voté (et proposé → brouillon pour le renvoyer), version votée figée, suppression
-- d'un brouillon seulement, exercice clos refusé.
CREATE OR REPLACE FUNCTION public.ent_trg_cg_budget_garde() RETURNS trigger AS $$
DECLARE
    v_ex TEXT;
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF OLD.etat <> 'brouillon' THEN
            RAISE EXCEPTION 'budget : seul un brouillon se supprime';
        END IF;
        RETURN OLD;
    END IF;
    IF TG_OP = 'INSERT' THEN
        SELECT e.etat INTO v_ex FROM public.ent_cg_exercice e WHERE e.etablissement_id = NEW.etablissement_id AND e.id = NEW.exercice_id;
        IF v_ex IS DISTINCT FROM 'ouvert' THEN
            RAISE EXCEPTION 'budget : exercice non ouvert';
        END IF;
        IF NEW.etat <> 'brouillon' THEN
            RAISE EXCEPTION 'budget : une version naît en brouillon';
        END IF;
        RETURN NEW;
    END IF;
    IF OLD.etat = 'vote' THEN
        RAISE EXCEPTION 'budget : version votée figée (décision modificative)';
    END IF;
    IF NEW.exercice_id <> OLD.exercice_id OR NEW.version <> OLD.version OR NEW.nature <> OLD.nature
       OR NEW.entite_id <> OLD.entite_id OR NEW.base_budget_id IS DISTINCT FROM OLD.base_budget_id THEN
        RAISE EXCEPTION 'budget : exercice, version et nature ne changent pas';
    END IF;
    IF NOT ((OLD.etat = 'brouillon' AND NEW.etat IN ('brouillon', 'propose'))
         OR (OLD.etat = 'propose' AND NEW.etat IN ('brouillon', 'vote'))) THEN
        RAISE EXCEPTION 'budget : transition % vers % refusée', OLD.etat, NEW.etat;
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_budget_garde ON public.ent_cg_budget;
CREATE TRIGGER ent_cg_budget_garde BEFORE INSERT OR UPDATE OR DELETE ON public.ent_cg_budget
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_budget_garde();

SELECT ent_rls_poser(ARRAY['ent_cg_budget', 'ent_cg_budget_ligne']);

-- Gestes budgétaires : liste fermée du journal.
ALTER TABLE public.ent_cg_geste DROP CONSTRAINT IF EXISTS ent_cg_geste_action_check;
ALTER TABLE public.ent_cg_geste ADD CONSTRAINT ent_cg_geste_action_check CHECK (action IN (
    'entite_creee', 'exercice_ouvert', 'periode_close', 'compte_ajoute', 'compte_active', 'compte_desactive',
    'tiers_cree', 'ecriture_saisie', 'ecriture_recalculee', 'ecriture_validee', 'ecriture_contrepassee',
    'integrite_controlee', 'faits_finances_comptabilises', 'fec_produit', 'section_creee', 'section_activee',
    'section_masquee', 'ligne_repartie', 'budget_cree', 'budget_ligne_saisie', 'budget_ligne_retiree', 'budget_propose',
    'budget_renvoye', 'budget_vote', 'budget_supprime'));
