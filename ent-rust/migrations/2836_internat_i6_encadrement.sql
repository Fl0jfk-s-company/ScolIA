-- 2836 — Socle 41, lot I6 : encadrement de nuit (§13 ; INT-210 à 214, 252 ; R-IT43).
--
-- 1. `ent_internat_besoin_encadrement` : effectif minimal par bâtiment et jour de semaine, daté.
-- 2. `ent_internat_astreinte` : chaîne d'astreinte datée à deux niveaux au moins (le socle 6 n'expose pas encore l'astreinte : D-069).
-- 3. `ent_internat_service_nuit` : le planning de nuit (qui, quel bâtiment, quelle nuit), prise et fin de service, transmission.
-- Règle 38 : fin de tableau MIGRATIONS ; aucune colonne JSON.

CREATE TABLE IF NOT EXISTS public.ent_internat_besoin_encadrement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    batiment_id UUID NOT NULL,
    jour_semaine SMALLINT NOT NULL CHECK (jour_semaine BETWEEN 1 AND 7),
    effectif_min SMALLINT NOT NULL CHECK (effectif_min BETWEEN 0 AND 20),
    du DATE NOT NULL,
    au DATE,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_internat_besoin_periode_chk CHECK (au IS NULL OR au >= du),
    CONSTRAINT ent_internat_besoin_batiment_fk FOREIGN KEY (etablissement_id, batiment_id) REFERENCES public.ent_batiment (etablissement_id, id),
    CONSTRAINT ent_internat_besoin_uq UNIQUE (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_internat_besoin_idx ON public.ent_internat_besoin_encadrement (etablissement_id, batiment_id, jour_semaine, du);

CREATE TABLE IF NOT EXISTS public.ent_internat_astreinte (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    niveau SMALLINT NOT NULL CHECK (niveau BETWEEN 1 AND 3),
    user_id UUID NOT NULL,
    du DATE NOT NULL,
    au DATE NOT NULL,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_le TIMESTAMPTZ,
    CONSTRAINT ent_internat_astreinte_periode_chk CHECK (au >= du AND au - du <= 31)
);
CREATE INDEX IF NOT EXISTS ent_internat_astreinte_idx ON public.ent_internat_astreinte (etablissement_id, du, au) WHERE retire_le IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_internat_service_nuit (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    batiment_id UUID NOT NULL,
    nuit DATE NOT NULL,
    user_id UUID NOT NULL,
    fonction TEXT NOT NULL CHECK (fonction IN ('aed', 'maitre_internat', 'cpe_loge', 'veilleur')),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    pris_le TIMESTAMPTZ,
    fin_le TIMESTAMPTZ,
    transmission_le TIMESTAMPTZ,
    retire_le TIMESTAMPTZ,
    CONSTRAINT ent_internat_service_ordre_chk CHECK ((fin_le IS NULL OR pris_le IS NOT NULL) AND (transmission_le IS NULL OR fin_le IS NOT NULL)),
    CONSTRAINT ent_internat_service_batiment_fk FOREIGN KEY (etablissement_id, batiment_id) REFERENCES public.ent_batiment (etablissement_id, id)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_internat_service_uq ON public.ent_internat_service_nuit (etablissement_id, batiment_id, nuit, user_id) WHERE retire_le IS NULL;

-- Le service se retire, jamais ne se supprime ; identité figée ; prise, fin et transmission ne se défont pas.
CREATE OR REPLACE FUNCTION public.ent_internat_service_nuit_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_internat_service_nuit : un service ne se supprime pas (il se retire)' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.batiment_id IS DISTINCT FROM OLD.batiment_id
       OR NEW.nuit IS DISTINCT FROM OLD.nuit OR NEW.user_id IS DISTINCT FROM OLD.user_id OR NEW.fonction IS DISTINCT FROM OLD.fonction THEN
        RAISE EXCEPTION 'ent_internat_service_nuit : bâtiment, nuit, personne et fonction ne changent pas' USING ERRCODE = '23514';
    END IF;
    IF (OLD.pris_le IS NOT NULL AND NEW.pris_le IS DISTINCT FROM OLD.pris_le) OR (OLD.fin_le IS NOT NULL AND NEW.fin_le IS DISTINCT FROM OLD.fin_le)
       OR (OLD.transmission_le IS NOT NULL AND NEW.transmission_le IS DISTINCT FROM OLD.transmission_le) OR (OLD.retire_le IS NOT NULL AND NEW.retire_le IS DISTINCT FROM OLD.retire_le) THEN
        RAISE EXCEPTION 'ent_internat_service_nuit : prise, fin, transmission et retrait sont définitifs' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_internat_service_nuit_garde_trg ON public.ent_internat_service_nuit;
CREATE TRIGGER ent_internat_service_nuit_garde_trg BEFORE UPDATE OR DELETE ON public.ent_internat_service_nuit
    FOR EACH ROW EXECUTE FUNCTION public.ent_internat_service_nuit_garde();

SELECT public.ent_rls_poser(ARRAY['ent_internat_besoin_encadrement', 'ent_internat_astreinte', 'ent_internat_service_nuit']);
