-- 2802 — Socle 40, lot R0 : passages au self (RR-03, RR-07, RR-08) et journal des lectures de consignes (RR-04).
--
-- * le numéro de badge n'est plus conservé : la colonne `badge_lu` devient `badge_empreinte` (`h1:` + SHA-256 de
--   « établissement : badge en minuscules ») ; les lignes existantes sont converties sur place ;
-- * un passage ne se supprime jamais et ne se modifie que par une ANNULATION motivée (cause codée, auteur, instant) ;
-- * un passage du passé se saisit a posteriori avec une cause codée ;
-- * `actor_user_id` devient un UUID ;
-- * journal en ajout seul des lectures de consignes alimentaires (qui, quand, quel élève).
-- Règle 38 : en fin de tableau MIGRATIONS ; les fonctions portent leur `search_path`.

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM information_schema.columns
                WHERE table_schema = 'public' AND table_name = 'ent_repas_passage' AND column_name = 'badge_lu') THEN
        ALTER TABLE public.ent_repas_passage RENAME COLUMN badge_lu TO badge_empreinte;
    END IF;
END $$;

UPDATE public.ent_repas_passage
   SET badge_empreinte = 'h1:' || encode(
           sha256(convert_to(etablissement_id::text || ':' || lower(btrim(badge_empreinte)), 'UTF8')), 'hex')
 WHERE badge_empreinte !~ '^h1:[0-9a-f]{64}$';

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_catalog.pg_constraint WHERE conname = 'ent_repas_passage_empreinte_chk') THEN
        ALTER TABLE public.ent_repas_passage
            ADD CONSTRAINT ent_repas_passage_empreinte_chk CHECK (badge_empreinte ~ '^h1:[0-9a-f]{64}$');
    END IF;
END $$;

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM information_schema.columns
                WHERE table_schema = 'public' AND table_name = 'ent_repas_passage'
                  AND column_name = 'actor_user_id' AND data_type = 'text') THEN
        ALTER TABLE public.ent_repas_passage
            ALTER COLUMN actor_user_id TYPE UUID
            USING (CASE WHEN actor_user_id ~* '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
                        THEN actor_user_id::uuid END);
    END IF;
END $$;

ALTER TABLE public.ent_repas_passage ADD COLUMN IF NOT EXISTS a_posteriori_cause TEXT;
ALTER TABLE public.ent_repas_passage ADD COLUMN IF NOT EXISTS annule_cause TEXT;
ALTER TABLE public.ent_repas_passage ADD COLUMN IF NOT EXISTS annule_le TIMESTAMPTZ;
ALTER TABLE public.ent_repas_passage ADD COLUMN IF NOT EXISTS annule_par UUID;

UPDATE public.ent_repas_passage SET annule_cause = 'autre', annule_le = COALESCE(annule_le, created_at)
 WHERE annule AND annule_cause IS NULL;

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_catalog.pg_constraint WHERE conname = 'ent_repas_passage_causes_chk') THEN
        ALTER TABLE public.ent_repas_passage ADD CONSTRAINT ent_repas_passage_causes_chk CHECK (
            (a_posteriori_cause IS NULL OR a_posteriori_cause IN
                ('erreur_eleve', 'doublon', 'oubli_badge', 'panne_lecteur', 'erreur_saisie', 'autre'))
            AND (annule_cause IS NULL OR annule_cause IN
                ('erreur_eleve', 'doublon', 'oubli_badge', 'panne_lecteur', 'erreur_saisie', 'autre'))
            AND (NOT annule OR annule_cause IS NOT NULL));
    END IF;
END $$;

-- Un passage est un fait : jamais supprimé, et seul le passage à « annulé » (avec sa cause) est possible.
CREATE OR REPLACE FUNCTION public.ent_trg_repas_passage_fait() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'passage au self : une ligne ne se supprime pas (annuler avec une cause)'
            USING ERRCODE = 'check_violation';
    END IF;
    -- Fusion de deux fiches d'élève : seul le repointage de `eleve_id` est permis (drapeau posé par la fusion).
    IF public.ent_fusion_en_cours() AND (to_jsonb(NEW) - 'eleve_id') = (to_jsonb(OLD) - 'eleve_id') THEN
        RETURN NEW;
    END IF;
    IF (NEW.id, NEW.etablissement_id, NEW.eleve_id, NEW.activite_id, NEW.jour, NEW.badge_empreinte, NEW.source,
        NEW.created_at, NEW.a_posteriori_cause)
       IS DISTINCT FROM
       (OLD.id, OLD.etablissement_id, OLD.eleve_id, OLD.activite_id, OLD.jour, OLD.badge_empreinte, OLD.source,
        OLD.created_at, OLD.a_posteriori_cause) THEN
        RAISE EXCEPTION 'passage au self : seul l''annulation est possible' USING ERRCODE = 'check_violation';
    END IF;
    IF OLD.annule AND NOT NEW.annule THEN
        RAISE EXCEPTION 'passage au self : une annulation ne se défait pas' USING ERRCODE = 'check_violation';
    END IF;
    IF OLD.annule AND (NEW.annule_cause IS DISTINCT FROM OLD.annule_cause
                       OR NEW.annule_le IS DISTINCT FROM OLD.annule_le
                       OR NEW.annule_par IS DISTINCT FROM OLD.annule_par) THEN
        RAISE EXCEPTION 'passage au self : annulation figée' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END
$$;

DROP TRIGGER IF EXISTS ent_repas_passage_fait ON public.ent_repas_passage;
CREATE TRIGGER ent_repas_passage_fait
    BEFORE UPDATE OR DELETE ON public.ent_repas_passage
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_repas_passage_fait();

-- Journal en ajout seul des lectures de consignes alimentaires (R-RS15) : qui, quand, quel élève.
CREATE TABLE IF NOT EXISTS public.ent_repas_consigne_lecture (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id  UUID NOT NULL,
    eleve_id          UUID,
    lecteur_user_id   UUID NOT NULL,
    contexte          TEXT NOT NULL,
    nb_eleves         INTEGER NOT NULL DEFAULT 1,
    nb_consignes      INTEGER NOT NULL DEFAULT 0,
    lu_le             TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repas_consigne_lecture_contexte_chk CHECK (contexte IN ('passage', 'liste_jour')),
    CONSTRAINT ent_repas_consigne_lecture_compteurs_chk CHECK (nb_eleves >= 0 AND nb_consignes >= 0),
    CONSTRAINT ent_repas_consigne_lecture_eleve_fkey
        FOREIGN KEY (etablissement_id, eleve_id) REFERENCES public.ent_eleve (etablissement_id, id)
);

CREATE INDEX IF NOT EXISTS ent_repas_consigne_lecture_idx
    ON public.ent_repas_consigne_lecture (etablissement_id, lu_le DESC);
CREATE INDEX IF NOT EXISTS ent_repas_consigne_lecture_eleve_idx
    ON public.ent_repas_consigne_lecture (etablissement_id, eleve_id, lu_le DESC)
    WHERE eleve_id IS NOT NULL;

CREATE OR REPLACE FUNCTION public.ent_trg_repas_consigne_lecture_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION 'journal des lectures de consignes : ajout seul' USING ERRCODE = 'check_violation';
END
$$;

DROP TRIGGER IF EXISTS ent_repas_consigne_lecture_ajout_seul ON public.ent_repas_consigne_lecture;
CREATE TRIGGER ent_repas_consigne_lecture_ajout_seul
    BEFORE UPDATE OR DELETE ON public.ent_repas_consigne_lecture
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_repas_consigne_lecture_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_repas_consigne_lecture']);
