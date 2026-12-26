-- 2454 — Socle 22, lot C2 (seconde partie) : éléments portés par une évaluation et positionnements saisis dans la grille
-- (`22_COMPETENCES.md` §4.4, §17.2 CMP-120 et CMP-123, §18 R-C1, R-C5, CC-19). La table de lien est celle que le socle 21
-- prévoit (`eva_evaluation_element`) ; le 22 la lit. Additive et rejouable ; RLS posée ; aucune colonne JSON.

CREATE TABLE IF NOT EXISTS public.eva_evaluation_element (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    evaluation_id UUID NOT NULL,
    element_id UUID NOT NULL,
    ordre SMALLINT NOT NULL DEFAULT 0,
    ajoute_par UUID NOT NULL,
    ajoute_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, evaluation_id, element_id),
    CONSTRAINT eva_evaluation_element_eval_fk FOREIGN KEY (evaluation_id, etablissement_id)
        REFERENCES public.eva_evaluation (id, etablissement_id) ON DELETE CASCADE,
    CONSTRAINT eva_evaluation_element_element_fk FOREIGN KEY (etablissement_id, element_id)
        REFERENCES public.cmp_element (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS eva_evaluation_element_element_idx ON public.eva_evaluation_element (etablissement_id, element_id);
SELECT ent_rls_poser(ARRAY['eva_evaluation_element']);

ALTER TABLE public.cmp_positionnement ADD COLUMN IF NOT EXISTS evaluation_id UUID;
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'cmp_positionnement_evaluation_fk') THEN
        ALTER TABLE public.cmp_positionnement ADD CONSTRAINT cmp_positionnement_evaluation_fk
            FOREIGN KEY (evaluation_id, etablissement_id) REFERENCES public.eva_evaluation (id, etablissement_id) ON DELETE RESTRICT;
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'cmp_positionnement_evaluation_chk') THEN
        ALTER TABLE public.cmp_positionnement ADD CONSTRAINT cmp_positionnement_evaluation_chk
            CHECK ((source = 'evaluation') = (evaluation_id IS NOT NULL));
    END IF;
END $$;
-- Un jugement vivant par (évaluation, élève, élément) : le corriger crée une version.
CREATE UNIQUE INDEX IF NOT EXISTS cmp_positionnement_evaluation_uq
    ON public.cmp_positionnement (etablissement_id, evaluation_id, eleve_id, element_id)
    WHERE evaluation_id IS NOT NULL AND annule_le IS NULL;

-- L'évaluation d'un positionnement ne change jamais (le reste de la garde est celui de 2444).
CREATE OR REPLACE FUNCTION public.cmp_positionnement_evaluation_fixe() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF NEW.evaluation_id IS DISTINCT FROM OLD.evaluation_id THEN
        RAISE EXCEPTION 'cmp_positionnement : l''évaluation d''un positionnement ne change pas' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS cmp_positionnement_evaluation_fixe ON public.cmp_positionnement;
CREATE TRIGGER cmp_positionnement_evaluation_fixe BEFORE UPDATE ON public.cmp_positionnement
    FOR EACH ROW EXECUTE FUNCTION public.cmp_positionnement_evaluation_fixe();

-- CC-19 : une évaluation annulée annule ses positionnements (historique gardé), quelle que soit la voie d'annulation.
CREATE OR REPLACE FUNCTION public.cmp_evaluation_annulee() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    UPDATE public.cmp_positionnement
       SET annule_le = now(), annule_par = COALESCE(NEW.modifie_par, auteur_user_id), motif_annulation_code = 'autre',
           version = version + 1, modifie_le = now()
     WHERE etablissement_id = NEW.etablissement_id AND evaluation_id = NEW.id AND annule_le IS NULL;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS cmp_evaluation_annulee ON public.eva_evaluation;
CREATE TRIGGER cmp_evaluation_annulee AFTER UPDATE OF etat ON public.eva_evaluation
    FOR EACH ROW WHEN (NEW.etat = 'annulee' AND OLD.etat IS DISTINCT FROM 'annulee')
    EXECUTE FUNCTION public.cmp_evaluation_annulee();

-- R-C5 : le statut du résultat (absent, à rattraper, dispensé, non rendu) s'applique à tous les éléments de l'évaluation. Un
-- élève positionné puis noté absent perd ses positionnements de cette évaluation (annulés, historique gardé) : sans cela la
-- famille lirait un niveau pour un devoir que l'élève n'a pas fait, et l'élément ne pourrait plus se retirer.
CREATE OR REPLACE FUNCTION public.cmp_resultat_sans_production() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    UPDATE public.cmp_positionnement
       SET annule_le = now(), annule_par = COALESCE(NEW.saisi_par, auteur_user_id), motif_annulation_code = 'autre',
           version = version + 1, modifie_le = now()
     WHERE etablissement_id = NEW.etablissement_id AND evaluation_id = NEW.evaluation_id AND eleve_id = NEW.eleve_id
       AND annule_le IS NULL;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS cmp_resultat_sans_production ON public.eva_resultat;
CREATE TRIGGER cmp_resultat_sans_production AFTER INSERT OR UPDATE OF statut ON public.eva_resultat
    FOR EACH ROW WHEN (NEW.statut IN ('absent', 'a_rattraper', 'dispense', 'non_rendu'))
    EXECUTE FUNCTION public.cmp_resultat_sans_production();
