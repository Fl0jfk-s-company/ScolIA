-- 7230 — Socle 40, lot R4 : réservations de repas (formule « réservation »).
--
-- Une réservation est un fait daté : un élève (ou sa famille, ou la restauration) réserve un repas d'un jour à un
-- service. Elle ne se supprime pas, elle s'annule. Aucun motif libre. La fonction de droit lit les réservations
-- actives ; l'annulation d'un repas du forfait reste une dispense (R0).

CREATE TABLE IF NOT EXISTS public.ent_repas_reservation (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    eleve_id          UUID NOT NULL,
    activite_id       UUID NOT NULL,
    jour              DATE NOT NULL,
    reserve_par       UUID,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    annule_le         TIMESTAMPTZ,
    annule_par        UUID,
    CONSTRAINT ent_repas_reservation_annule_chk CHECK (annule_le IS NOT NULL OR annule_par IS NULL),
    CONSTRAINT ent_repas_reservation_eleve_fkey
        FOREIGN KEY (etablissement_id, eleve_id) REFERENCES public.ent_eleve (etablissement_id, id),
    CONSTRAINT ent_repas_reservation_activite_fkey
        FOREIGN KEY (etablissement_id, activite_id) REFERENCES public.ent_repas_activite (etablissement_id, id)
);

CREATE UNIQUE INDEX IF NOT EXISTS ent_repas_reservation_active_uq
    ON public.ent_repas_reservation (etablissement_id, eleve_id, activite_id, jour) WHERE annule_le IS NULL;
CREATE INDEX IF NOT EXISTS ent_repas_reservation_jour_idx
    ON public.ent_repas_reservation (etablissement_id, jour) WHERE annule_le IS NULL;

CREATE OR REPLACE FUNCTION public.ent_trg_repas_reservation_fait() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'réservation : une ligne ne se supprime pas (annuler)' USING ERRCODE = 'check_violation';
    END IF;
    IF public.ent_fusion_en_cours() AND (to_jsonb(NEW) - 'eleve_id') = (to_jsonb(OLD) - 'eleve_id') THEN
        RETURN NEW;
    END IF;
    IF (NEW.id, NEW.etablissement_id, NEW.eleve_id, NEW.activite_id, NEW.jour, NEW.reserve_par, NEW.cree_le)
       IS DISTINCT FROM
       (OLD.id, OLD.etablissement_id, OLD.eleve_id, OLD.activite_id, OLD.jour, OLD.reserve_par, OLD.cree_le) THEN
        RAISE EXCEPTION 'réservation : seule l''annulation est possible' USING ERRCODE = 'check_violation';
    END IF;
    IF OLD.annule_le IS NOT NULL THEN
        RAISE EXCEPTION 'réservation : une annulation ne se défait pas' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END
$$;

DROP TRIGGER IF EXISTS ent_repas_reservation_fait ON public.ent_repas_reservation;
CREATE TRIGGER ent_repas_reservation_fait
    BEFORE UPDATE OR DELETE ON public.ent_repas_reservation
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_repas_reservation_fait();

SELECT ent_rls_poser(ARRAY['ent_repas_reservation']);
