-- 2745 — Socle 37 orientation, lot OR4 « carnet de parcours de l'élève »
-- (`37_ORIENTATION.md` §9 ; ORI-180 à 187, R-OR23, R-OR24).
--
-- 1. `ent_ori_carnet_entree` : le carnet appartient à l'élève. Une entrée (réflexion, intérêt, retour d'activité, document, formation
--    repérée) porte sa **visibilité** : privée (l'élève seul), partagée avec l'équipe (PP, référent, direction), partagée avec la famille.
--    Suppression logique par l'élève (rien n'est visible d'un tiers ensuite).
-- 2. `ent_ori_carnet_commentaire` : encouragement ou ressource d'un personnel sur une entrée **partagée** ; l'élève le voit.
-- Additive et rejouable ; fonctions à `search_path` fixé ; RLS par `ent_rls_poser` ; aucune colonne JSON.

CREATE TABLE IF NOT EXISTS public.ent_ori_carnet_entree (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    annee_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('reflexion', 'interet', 'retour_activite', 'document', 'formation')),
    titre TEXT NOT NULL CHECK (char_length(btrim(titre)) BETWEEN 1 AND 200),
    contenu TEXT CHECK (contenu IS NULL OR char_length(btrim(contenu)) BETWEEN 1 AND 4000),
    formation_id UUID,
    activite_id UUID,
    visibilite TEXT NOT NULL DEFAULT 'partagee_equipe' CHECK (visibilite IN ('privee', 'partagee_equipe', 'partagee_famille')),
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    supprime_le TIMESTAMPTZ,
    CONSTRAINT ent_ori_carnet_entree_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ori_carnet_entree_formation_chk CHECK (nature <> 'formation' OR formation_id IS NOT NULL),
    CONSTRAINT ent_ori_carnet_entree_annee_fk FOREIGN KEY (etablissement_id, annee_id)
        REFERENCES public.ent_annee_scolaire (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ori_carnet_entree_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ori_carnet_entree_formation_fk FOREIGN KEY (etablissement_id, formation_id)
        REFERENCES public.ent_ori_formation_cible (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ori_carnet_entree_activite_fk FOREIGN KEY (etablissement_id, activite_id)
        REFERENCES public.ent_ori_activite (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_ori_carnet_entree_eleve_idx ON public.ent_ori_carnet_entree (etablissement_id, eleve_id, cree_le DESC);

CREATE TABLE IF NOT EXISTS public.ent_ori_carnet_commentaire (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entree_id UUID NOT NULL,
    auteur_user_id UUID NOT NULL,
    texte TEXT NOT NULL CHECK (char_length(btrim(texte)) BETWEEN 1 AND 1000),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ori_carnet_commentaire_entree_fk FOREIGN KEY (etablissement_id, entree_id)
        REFERENCES public.ent_ori_carnet_entree (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_ori_carnet_commentaire_entree_idx ON public.ent_ori_carnet_commentaire (etablissement_id, entree_id, cree_le);

-- Garde des entrées : l'élève, l'année et la date de création ne changent jamais ; une entrée supprimée ne se réécrit plus ;
-- aucune suppression physique.
CREATE OR REPLACE FUNCTION public.ent_ori_carnet_entree_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_ori_carnet_entree : une entrée se supprime logiquement (supprime_le)' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id
       OR NEW.annee_id IS DISTINCT FROM OLD.annee_id OR NEW.nature IS DISTINCT FROM OLD.nature OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'ent_ori_carnet_entree : élève, année et nature ne changent pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.supprime_le IS NOT NULL THEN
        RAISE EXCEPTION 'ent_ori_carnet_entree : une entrée supprimée ne se modifie plus' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_ori_carnet_entree_garde_trg ON public.ent_ori_carnet_entree;
CREATE TRIGGER ent_ori_carnet_entree_garde_trg BEFORE UPDATE OR DELETE ON public.ent_ori_carnet_entree
    FOR EACH ROW EXECUTE FUNCTION public.ent_ori_carnet_entree_garde();

-- Garde des commentaires : ajout seul, et seulement sur une entrée partagée et non supprimée (R-OR23 : jamais sur du privé).
CREATE OR REPLACE FUNCTION public.ent_ori_carnet_commentaire_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_vis TEXT;
    v_sup TIMESTAMPTZ;
BEGIN
    IF TG_OP <> 'INSERT' THEN
        RAISE EXCEPTION 'ent_ori_carnet_commentaire : un commentaire ne se modifie ni ne se supprime' USING ERRCODE = '23514';
    END IF;
    SELECT e.visibilite, e.supprime_le INTO v_vis, v_sup FROM public.ent_ori_carnet_entree e WHERE e.etablissement_id = NEW.etablissement_id AND e.id = NEW.entree_id;
    IF v_vis IS NULL OR v_vis = 'privee' OR v_sup IS NOT NULL THEN
        RAISE EXCEPTION 'ent_ori_carnet_commentaire : on ne commente qu''une entrée partagée' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_ori_carnet_commentaire_garde_trg ON public.ent_ori_carnet_commentaire;
CREATE TRIGGER ent_ori_carnet_commentaire_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_ori_carnet_commentaire
    FOR EACH ROW EXECUTE FUNCTION public.ent_ori_carnet_commentaire_garde();

SELECT public.ent_rls_poser(ARRAY['ent_ori_carnet_entree', 'ent_ori_carnet_commentaire']);
