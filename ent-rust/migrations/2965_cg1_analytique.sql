-- 2965 — Socle 48 (comptabilité), lots CG1 et CG11 (début) : analytique à axes fixes (`48_COMPTABILITE.md` §16, D-048 : axes fixes
-- activité, séjour, pôle et discipline, site ; pas d'axe libre). Une ligne de charge ou de produit se répartit entre les sections d'un
-- axe ; la répartition ne se modifie qu'en brouillard et doit couvrir exactement le montant de la ligne à la validation (service).
-- Additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_cg_axe (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    code TEXT NOT NULL CHECK (code ~ '^[a-z0-9_]{2,30}$'),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 80),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_axe_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_axe_code_uq UNIQUE (etablissement_id, entite_id, code),
    CONSTRAINT ent_cg_axe_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_cg_section (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    axe_id UUID NOT NULL,
    code TEXT NOT NULL CHECK (code ~ '^[a-z0-9_]{2,40}$'),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 120),
    -- Section née d'un autre socle (un séjour du 42 : une section) ; sans nom de personne.
    source_type TEXT CHECK (source_type IS NULL OR source_type ~ '^[a-z0-9_]{2,40}$'),
    source_id UUID,
    actif BOOLEAN NOT NULL DEFAULT true,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_section_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_section_code_uq UNIQUE (etablissement_id, axe_id, code),
    CONSTRAINT ent_cg_section_source_chk CHECK ((source_type IS NULL) = (source_id IS NULL)),
    CONSTRAINT ent_cg_section_axe_fk FOREIGN KEY (etablissement_id, axe_id)
        REFERENCES public.ent_cg_axe (etablissement_id, id) ON DELETE RESTRICT
);

-- Clé étrangère composite vers les lignes d'écriture : il leur manquait l'unicité (établissement, id).
DO $$ BEGIN
    ALTER TABLE public.ent_cg_ecriture_ligne ADD CONSTRAINT ent_cg_ecriture_ligne_etab_id_uq UNIQUE (etablissement_id, id);
EXCEPTION WHEN duplicate_object OR duplicate_table THEN NULL; END $$;

CREATE TABLE IF NOT EXISTS public.ent_cg_ecriture_analytique (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    ligne_id UUID NOT NULL,
    section_id UUID NOT NULL,
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_ecriture_analytique_uq UNIQUE (etablissement_id, ligne_id, section_id),
    CONSTRAINT ent_cg_ecriture_analytique_ligne_fk FOREIGN KEY (etablissement_id, ligne_id)
        REFERENCES public.ent_cg_ecriture_ligne (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_ecriture_analytique_section_fk FOREIGN KEY (etablissement_id, section_id)
        REFERENCES public.ent_cg_section (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_cg_ecriture_analytique_section_idx ON public.ent_cg_ecriture_analytique (etablissement_id, section_id);

-- Gardes : brouillard seulement ; lignes de charge ou de produit (classes 6 et 7) ; section de la même entité que la ligne et active ;
-- le cumul des parts d'un même axe ne dépasse pas le montant de la ligne.
CREATE OR REPLACE FUNCTION public.ent_trg_cg_analytique_garde() RETURNS trigger AS $$
DECLARE
    v_ligne RECORD;
    v_sec RECORD;
    v_autres BIGINT;
    v_ref RECORD;
BEGIN
    v_ref := CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END;
    SELECT e.etat, e.entite_id, l.debit_centimes + l.credit_centimes AS montant, c.classe INTO v_ligne
      FROM public.ent_cg_ecriture_ligne l
      JOIN public.ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id
      JOIN public.ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id
     WHERE l.etablissement_id = v_ref.etablissement_id AND l.id = v_ref.ligne_id;
    IF v_ligne.etat IS DISTINCT FROM 'brouillard' THEN
        RAISE EXCEPTION 'analytique : écriture validée, répartition immuable (contrepasser)';
    END IF;
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    IF TG_OP = 'UPDATE' AND (NEW.ligne_id <> OLD.ligne_id OR NEW.section_id <> OLD.section_id) THEN
        RAISE EXCEPTION 'analytique : ligne et section ne changent pas (supprimer puis recréer)';
    END IF;
    IF v_ligne.classe NOT IN (6, 7) THEN
        RAISE EXCEPTION 'analytique : seules les lignes de charge et de produit (classes 6 et 7) se répartissent';
    END IF;
    SELECT s.entite_id, s.actif, s.axe_id INTO v_sec FROM public.ent_cg_section s
     WHERE s.etablissement_id = NEW.etablissement_id AND s.id = NEW.section_id;
    IF v_sec.entite_id <> v_ligne.entite_id THEN
        RAISE EXCEPTION 'analytique : section d''une autre entité';
    END IF;
    IF TG_OP = 'INSERT' AND NOT v_sec.actif THEN
        RAISE EXCEPTION 'analytique : section inactive';
    END IF;
    SELECT COALESCE(sum(a.montant_centimes), 0) INTO v_autres
      FROM public.ent_cg_ecriture_analytique a
      JOIN public.ent_cg_section s ON s.etablissement_id = a.etablissement_id AND s.id = a.section_id
     WHERE a.etablissement_id = NEW.etablissement_id AND a.ligne_id = NEW.ligne_id AND s.axe_id = v_sec.axe_id AND a.id <> NEW.id;
    IF v_autres + NEW.montant_centimes > v_ligne.montant THEN
        RAISE EXCEPTION 'analytique : la répartition d''un axe dépasse le montant de la ligne';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_analytique_garde ON public.ent_cg_ecriture_analytique;
CREATE TRIGGER ent_cg_analytique_garde BEFORE INSERT OR UPDATE OR DELETE ON public.ent_cg_ecriture_analytique
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_analytique_garde();

SELECT ent_rls_poser(ARRAY['ent_cg_axe', 'ent_cg_section', 'ent_cg_ecriture_analytique']);

-- Gestes ajoutés par CG1c (faits 24 et 25), CG8 (FEC) et l'analytique : l'action doit figurer dans la liste fermée du journal.
ALTER TABLE public.ent_cg_geste DROP CONSTRAINT IF EXISTS ent_cg_geste_action_check;
ALTER TABLE public.ent_cg_geste ADD CONSTRAINT ent_cg_geste_action_check CHECK (action IN (
    'entite_creee', 'exercice_ouvert', 'periode_close', 'compte_ajoute', 'compte_active', 'compte_desactive',
    'tiers_cree', 'ecriture_saisie', 'ecriture_recalculee', 'ecriture_validee', 'ecriture_contrepassee',
    'integrite_controlee', 'faits_finances_comptabilises', 'fec_produit', 'section_creee', 'section_activee',
    'section_masquee', 'ligne_repartie'));
