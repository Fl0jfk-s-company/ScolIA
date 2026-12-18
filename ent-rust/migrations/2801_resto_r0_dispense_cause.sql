-- 2801 — Socle 40, lot R0 : cause codée des dispenses de repas (RR-02, RR-09).
--
-- Le motif libre d'une dispense (texte saisi par la famille : la santé peut s'y glisser) est GELÉ : plus
-- aucune écriture libre, plus aucune lecture ni événement. La raison est désormais un CODE (`cause`).
-- Le texte hérité reste en base jusqu'à la migration 2819 (retrait sur décision et sauvegarde vérifiée).
-- Règle 38 : en fin de tableau MIGRATIONS ; la fonction porte son `search_path`.

ALTER TABLE public.ent_eleve_dispense_repas ADD COLUMN IF NOT EXISTS cause TEXT NOT NULL DEFAULT 'autre';
ALTER TABLE public.ent_eleve_dispense_repas ADD COLUMN IF NOT EXISTS pose_par UUID;
ALTER TABLE public.ent_eleve_dispense_repas ADD COLUMN IF NOT EXISTS annulee_le TIMESTAMPTZ;
ALTER TABLE public.ent_eleve_dispense_repas ADD COLUMN IF NOT EXISTS annulee_par UUID;

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_catalog.pg_constraint WHERE conname = 'ent_eleve_dispense_repas_cause_chk') THEN
        ALTER TABLE public.ent_eleve_dispense_repas
            ADD CONSTRAINT ent_eleve_dispense_repas_cause_chk CHECK (cause IN (
                'absence_annoncee', 'sortie_scolaire', 'voyage', 'stage', 'panier_fourni', 'rendez_vous', 'autre'));
    END IF;
END $$;

-- Le « motif » d'une ligne nouvelle est toujours le code de la cause ; il ne change plus ensuite.
CREATE OR REPLACE FUNCTION public.ent_trg_dispense_repas_cause() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        NEW.motif := NEW.cause;
    ELSE
        -- Fusion de deux fiches d'élève : seul le repointage de `eleve_id` est permis (drapeau posé par la fusion).
        IF public.ent_fusion_en_cours() AND (to_jsonb(NEW) - 'eleve_id') = (to_jsonb(OLD) - 'eleve_id') THEN
            RETURN NEW;
        END IF;
        IF NEW.motif IS DISTINCT FROM OLD.motif OR NEW.cause IS DISTINCT FROM OLD.cause
           OR NEW.jour IS DISTINCT FROM OLD.jour OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id
           OR NEW.activite_id IS DISTINCT FROM OLD.activite_id OR NEW.source IS DISTINCT FROM OLD.source THEN
            RAISE EXCEPTION 'dispense de repas : seule l''annulation est possible' USING ERRCODE = 'check_violation';
        END IF;
        IF OLD.annulee AND NOT NEW.annulee THEN
            RAISE EXCEPTION 'dispense de repas : une annulation ne se défait pas' USING ERRCODE = 'check_violation';
        END IF;
    END IF;
    RETURN NEW;
END
$$;

DROP TRIGGER IF EXISTS ent_dispense_repas_cause ON public.ent_eleve_dispense_repas;
CREATE TRIGGER ent_dispense_repas_cause
    BEFORE INSERT OR UPDATE ON public.ent_eleve_dispense_repas
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_dispense_repas_cause();
