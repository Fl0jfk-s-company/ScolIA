-- 2525 — Socle 26, lot B5c : membres de la commission du fonds social (consultation pseudonymisée, journalisée).
-- Additive et rejouable ; RLS posée. Plage 2520–2539 du socle 26.
--
-- - `brs_fonds_membre` : un compte existant de l'établissement (représentant de parents, personnel…) désigné membre de la commission
--   d'un fonds, pour une période. Jamais supprimé ; seul le retrait (renseigner `fin`, une fois) modifie une ligne.
-- - `brs_fonds_consultation` : journal en ajout seul de chaque lecture de la commission par un membre (qui, quel fonds, combien de lignes).
-- Le droit `bourses.commission_lire` n'est donné par aucun rôle : il découle de cette appartenance (contrôlée par le service).

CREATE TABLE IF NOT EXISTS public.brs_fonds_membre (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fonds_id UUID NOT NULL,
    user_id UUID NOT NULL,
    debut DATE NOT NULL,
    fin DATE,
    ajoute_par UUID NOT NULL,
    retire_par UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT brs_fonds_membre_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT brs_fonds_membre_fonds_fk FOREIGN KEY (etablissement_id, fonds_id)
        REFERENCES public.brs_fonds (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT brs_fonds_membre_periode_ck CHECK (fin IS NULL OR fin >= debut),
    CONSTRAINT brs_fonds_membre_retrait_ck CHECK ((fin IS NULL) = (retire_par IS NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS brs_fonds_membre_actif_uq
    ON public.brs_fonds_membre (etablissement_id, fonds_id, user_id) WHERE fin IS NULL;
CREATE INDEX IF NOT EXISTS brs_fonds_membre_user_idx ON public.brs_fonds_membre (etablissement_id, user_id);

CREATE OR REPLACE FUNCTION public.brs_fonds_membre_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'brs_fonds_membre : un membre ne s''efface pas (retirez-le)' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.fonds_id IS DISTINCT FROM OLD.fonds_id OR NEW.user_id IS DISTINCT FROM OLD.user_id
       OR NEW.debut IS DISTINCT FROM OLD.debut OR NEW.ajoute_par IS DISTINCT FROM OLD.ajoute_par
       OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'brs_fonds_membre : seul le retrait modifie une ligne' USING ERRCODE = '23514';
    END IF;
    IF OLD.fin IS NOT NULL THEN
        RAISE EXCEPTION 'brs_fonds_membre : un retrait est définitif' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS brs_fonds_membre_garde ON public.brs_fonds_membre;
CREATE TRIGGER brs_fonds_membre_garde BEFORE UPDATE OR DELETE ON public.brs_fonds_membre
    FOR EACH ROW EXECUTE FUNCTION public.brs_fonds_membre_garde();

CREATE TABLE IF NOT EXISTS public.brs_fonds_consultation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fonds_id UUID NOT NULL,
    user_id UUID NOT NULL,
    nb_lignes INTEGER NOT NULL CHECK (nb_lignes >= 0),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT brs_fonds_consultation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT brs_fonds_consultation_fonds_fk FOREIGN KEY (etablissement_id, fonds_id)
        REFERENCES public.brs_fonds (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS brs_fonds_consultation_fonds_idx ON public.brs_fonds_consultation (etablissement_id, fonds_id, cree_le DESC);
DROP TRIGGER IF EXISTS brs_fonds_consultation_garde ON public.brs_fonds_consultation;
CREATE TRIGGER brs_fonds_consultation_garde BEFORE UPDATE OR DELETE ON public.brs_fonds_consultation
    FOR EACH ROW EXECUTE FUNCTION public.brs_ajout_seul();

SELECT ent_rls_poser(ARRAY['brs_fonds_membre', 'brs_fonds_consultation']);
