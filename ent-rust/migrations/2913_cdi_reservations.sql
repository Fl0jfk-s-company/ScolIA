-- 2913 — Socle 45 (CDI), lot BIB3 : réservations de notices (`45_CDI.md` §10.4, CDI-153 à CDI-156, R-CDI1, R-CDI2 bis).
-- Une réservation vise une NOTICE (pas un exemplaire) ; la file est l'ordre de création. Quand un exemplaire revient,
-- il est mis de côté pour la première réservation en attente (statut d'exemplaire `reserve`, 7 jours). Le lien nominatif
-- personne ↔ titre n'a de sens que tant que la réservation est active (R-CDI1) : à sa clôture (retirée, annulée, expirée)
-- la personne est détachée dans la même instruction, sans historique de lecture.
-- Additive et rejouable. Règle 38 : en fin de tableau MIGRATIONS ; RLS par `ent_rls_poser`. Numéro de la réserve 2913–2918.

CREATE TABLE IF NOT EXISTS public.ent_reservation (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    notice_id        UUID NOT NULL,
    personne_id      UUID REFERENCES public.ent_personne (id),
    etat             TEXT NOT NULL DEFAULT 'en_attente',
    exemplaire_id    UUID,
    disponible_le    TIMESTAMPTZ,
    expire_le        TIMESTAMPTZ,
    cloturee_le      TIMESTAMPTZ,
    version          INTEGER NOT NULL DEFAULT 1,
    cree_le          TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le       TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_reservation_etat_chk CHECK (etat IN ('en_attente', 'disponible', 'retiree', 'annulee', 'expiree')),
    CONSTRAINT ent_reservation_disponible_chk CHECK (
        etat <> 'disponible' OR (exemplaire_id IS NOT NULL AND disponible_le IS NOT NULL AND expire_le IS NOT NULL)),
    -- Active : une personne ; close : plus de lien nominatif (R-CDI1).
    CONSTRAINT ent_reservation_personne_chk CHECK (
        (etat IN ('en_attente', 'disponible') AND personne_id IS NOT NULL AND cloturee_le IS NULL)
        OR (etat NOT IN ('en_attente', 'disponible') AND personne_id IS NULL AND cloturee_le IS NOT NULL)),
    CONSTRAINT ent_reservation_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_reservation_notice_fkey FOREIGN KEY (etablissement_id, notice_id)
        REFERENCES public.ent_cdi_notice (etablissement_id, id),
    CONSTRAINT ent_reservation_exemplaire_fkey FOREIGN KEY (etablissement_id, exemplaire_id)
        REFERENCES public.ent_exemplaire (etablissement_id, id)
);
-- Une personne ne réserve une notice qu'une fois à la fois.
CREATE UNIQUE INDEX IF NOT EXISTS ent_reservation_active_uq
    ON public.ent_reservation (etablissement_id, notice_id, personne_id) WHERE etat IN ('en_attente', 'disponible');
CREATE INDEX IF NOT EXISTS ent_reservation_file_idx
    ON public.ent_reservation (etablissement_id, notice_id, cree_le, id) WHERE etat = 'en_attente';
CREATE INDEX IF NOT EXISTS ent_reservation_personne_idx
    ON public.ent_reservation (etablissement_id, personne_id) WHERE personne_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS ent_reservation_expire_idx
    ON public.ent_reservation (etablissement_id, expire_le) WHERE etat = 'disponible';
-- Un exemplaire n'est mis de côté que pour une réservation à la fois.
CREATE UNIQUE INDEX IF NOT EXISTS ent_reservation_exemplaire_uq
    ON public.ent_reservation (etablissement_id, exemplaire_id) WHERE etat = 'disponible';

-- Une réservation ne se supprime pas ; son identité est figée.
CREATE OR REPLACE FUNCTION public.ent_trg_reservation_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'CDI : une réservation ne se supprime pas' USING ERRCODE = 'check_violation';
    END IF;
    IF (NEW.id, NEW.etablissement_id, NEW.notice_id, NEW.cree_le)
       IS DISTINCT FROM (OLD.id, OLD.etablissement_id, OLD.notice_id, OLD.cree_le) THEN
        RAISE EXCEPTION 'CDI : identité et notice d''une réservation sont figées' USING ERRCODE = 'check_violation';
    END IF;
    IF OLD.etat IN ('retiree', 'annulee', 'expiree') THEN
        RAISE EXCEPTION 'CDI : une réservation close ne se modifie plus' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END
$$;
DROP TRIGGER IF EXISTS ent_reservation_garde ON public.ent_reservation;
CREATE TRIGGER ent_reservation_garde BEFORE UPDATE OR DELETE ON public.ent_reservation
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_reservation_garde();

SELECT ent_rls_poser(ARRAY['ent_reservation']);
