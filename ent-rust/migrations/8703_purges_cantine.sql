-- Fiche 40, RES-227 (§22.3) : purge des passages au self et des lectures de consignes, selon la durée de conservation
-- validée, par le même geste que les purges du périscolaire (7986). La suppression reste refusée hors de la
-- transaction de purge. Rejouable et additive.
ALTER TABLE public.ent_per_purge DROP CONSTRAINT IF EXISTS ent_per_purge_categorie_check;
ALTER TABLE public.ent_per_purge ADD CONSTRAINT ent_per_purge_categorie_check
    CHECK (categorie IN ('presences', 'transports', 'covoiturage', 'cantine_passages', 'cantine_consignes'));

CREATE OR REPLACE FUNCTION public.ent_trg_repas_passage_fait() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' AND current_setting('ent.per_purge', true) = 'on' THEN
        RETURN OLD;
    END IF;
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

CREATE OR REPLACE FUNCTION public.ent_trg_repas_consigne_lecture_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' AND current_setting('ent.per_purge', true) = 'on' THEN
        RETURN OLD;
    END IF;
    RAISE EXCEPTION 'journal des lectures de consignes : ajout seul' USING ERRCODE = 'check_violation';
END
$$;
