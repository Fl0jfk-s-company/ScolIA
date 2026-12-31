-- 7986 — Socle 43, PS12 (PSC-239) : purge des données périscolaires, transports et covoiturage selon les durées de
-- conservation validées, décidée par une personne (même procédé que l'internat, 7255). Additive et rejouable (E8).
CREATE TABLE IF NOT EXISTS public.ent_per_purge (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    categorie TEXT NOT NULL CHECK (categorie IN ('presences', 'transports', 'covoiturage')),
    jusqu_au DATE NOT NULL,
    duree_mois INTEGER NOT NULL CHECK (duree_mois >= 0),
    nb_lignes BIGINT NOT NULL CHECK (nb_lignes >= 0),
    fait_par UUID NOT NULL REFERENCES public.ent_user (id),
    fait_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_per_purge_etab_id_uq UNIQUE (etablissement_id, id)
);
DROP TRIGGER IF EXISTS ent_per_purge_ajout_seul ON public.ent_per_purge;
CREATE TRIGGER ent_per_purge_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_per_purge
    FOR EACH ROW EXECUTE FUNCTION public.ent_internat_i2_ajout_seul();
SELECT public.ent_rls_poser(ARRAY['ent_per_purge']);

-- La suppression ne passe que dans la transaction de purge (`ent.per_purge = 'on'`), sur les seules tables purgées.
CREATE OR REPLACE FUNCTION public.ent_per_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' AND current_setting('ent.per_purge', true) = 'on'
       AND TG_TABLE_NAME IN ('ent_per_presence', 'ent_per_ponctuel', 'ent_transport_abonnement') THEN
        RETURN OLD;
    END IF;
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION '%: aucune suppression (historique conservé)', TG_TABLE_NAME USING ERRCODE = '23514';
    END IF;
    IF TG_TABLE_NAME = 'ent_per_inscription' AND TG_OP = 'UPDATE' THEN
        IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
           OR NEW.activite_id IS DISTINCT FROM OLD.activite_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id THEN
            RAISE EXCEPTION 'ent_per_inscription : activité et élève ne changent pas' USING ERRCODE = '23514';
        END IF;
        IF OLD.etat = 'retire' THEN
            RAISE EXCEPTION 'ent_per_inscription : une inscription retirée ne se rouvre pas (en créer une autre)' USING ERRCODE = '23514';
        END IF;
    ELSIF TG_TABLE_NAME = 'ent_per_seance' AND TG_OP = 'UPDATE' THEN
        IF NEW.id IS DISTINCT FROM OLD.id OR NEW.activite_id IS DISTINCT FROM OLD.activite_id OR NEW.jour IS DISTINCT FROM OLD.jour THEN
            RAISE EXCEPTION 'ent_per_seance : activité et jour ne changent pas' USING ERRCODE = '23514';
        END IF;
        IF OLD.etat = 'annulee' THEN
            RAISE EXCEPTION 'ent_per_seance : une séance annulée ne se rouvre pas' USING ERRCODE = '23514';
        END IF;
    ELSIF TG_TABLE_NAME = 'ent_transport_abonnement' AND TG_OP = 'UPDATE' THEN
        IF NEW.id IS DISTINCT FROM OLD.id OR NEW.ligne_id IS DISTINCT FROM OLD.ligne_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id
           OR NEW.arret_montee_id IS DISTINCT FROM OLD.arret_montee_id OR NEW.arret_descente_id IS DISTINCT FROM OLD.arret_descente_id
           OR NEW.du IS DISTINCT FROM OLD.du OR NEW.source IS DISTINCT FROM OLD.source THEN
            RAISE EXCEPTION 'ent_transport_abonnement : seule la fin ou la clôture change' USING ERRCODE = '23514';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
