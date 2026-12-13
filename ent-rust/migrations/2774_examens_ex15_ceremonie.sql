-- 2774 — Socle 38 examens, lot EX15 « cérémonie de remise » (`38_EXAMENS.md` ; EXA-440 à 452, R-EX29, R-EX30).
--
-- 1. `ent_exa_ceremonie` : une cérémonie (titre, date, lieu), préparée → convoquée → tenue, ou annulée.
-- 2. `ent_exa_ceremonie_invite` : un élève invité ; pour un mineur, l'accord du responsable (titulaire) pour figurer sur une liste
--    publiée ; réponse de présence.
-- 3. `ent_exa_ceremonie_opposition` : l'opposition au droit à l'image et à la publication (R-EX29), déposée par l'élève majeur ou un
--    titulaire, levée plus tard sans effacer l'historique. Une opposition vivante exclut l'élève de toute liste publiée.
-- Aucun lien public n'existe dans ce lot (R-EX30) : aucune table de jeton. Additive et rejouable ; RLS ; aucune colonne JSON.

CREATE TABLE IF NOT EXISTS public.ent_exa_ceremonie (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    titre TEXT NOT NULL CHECK (char_length(btrim(titre)) BETWEEN 1 AND 160),
    lieu TEXT CHECK (lieu IS NULL OR char_length(btrim(lieu)) BETWEEN 1 AND 160),
    a_lieu_le TIMESTAMPTZ NOT NULL,
    etat TEXT NOT NULL DEFAULT 'preparee' CHECK (etat IN ('preparee', 'convoquee', 'tenue', 'annulee')),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_ceremonie_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_ceremonie_annee_fk FOREIGN KEY (etablissement_id, annee_id)
        REFERENCES public.ent_annee_scolaire (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_exa_ceremonie_invite (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    ceremonie_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    accord_responsable BOOLEAN NOT NULL DEFAULT false,
    accord_par UUID,
    accord_le TIMESTAMPTZ,
    presence TEXT NOT NULL DEFAULT 'attendue' CHECK (presence IN ('attendue', 'confirmee', 'declinee')),
    ajoute_par UUID NOT NULL,
    ajoute_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_ceremonie_invite_uq UNIQUE (etablissement_id, ceremonie_id, eleve_id),
    CONSTRAINT ent_exa_ceremonie_invite_accord_chk CHECK (accord_responsable = (accord_le IS NOT NULL) AND (accord_le IS NULL) = (accord_par IS NULL)),
    CONSTRAINT ent_exa_ceremonie_invite_fk FOREIGN KEY (etablissement_id, ceremonie_id)
        REFERENCES public.ent_exa_ceremonie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_ceremonie_invite_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_exa_ceremonie_opposition (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    ceremonie_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    deposee_par UUID NOT NULL,
    deposee_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    levee_par UUID,
    levee_le TIMESTAMPTZ,
    CONSTRAINT ent_exa_ceremonie_opposition_levee_chk CHECK ((levee_le IS NULL) = (levee_par IS NULL)),
    CONSTRAINT ent_exa_ceremonie_opposition_fk FOREIGN KEY (etablissement_id, ceremonie_id)
        REFERENCES public.ent_exa_ceremonie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_ceremonie_opposition_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_exa_ceremonie_opposition_vivante_uq
    ON public.ent_exa_ceremonie_opposition (etablissement_id, ceremonie_id, eleve_id) WHERE levee_le IS NULL;

-- Cérémonie : jamais supprimée, l'état n'avance que dans le sens préparée → convoquée → tenue ; annulée est définitif.
CREATE OR REPLACE FUNCTION public.ent_exa_ceremonie_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_exa_ceremonie : une cérémonie ne se supprime pas, elle s''annule' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'INSERT' THEN
        IF NEW.etat <> 'preparee' THEN
            RAISE EXCEPTION 'ent_exa_ceremonie : une cérémonie naît préparée' USING ERRCODE = '23514';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.annee_id IS DISTINCT FROM OLD.annee_id
       OR NEW.cree_par IS DISTINCT FROM OLD.cree_par OR NEW.cree_le IS DISTINCT FROM OLD.cree_le
       OR OLD.etat IN ('tenue', 'annulee')
       OR (OLD.etat = 'convoquee' AND NEW.etat = 'preparee') THEN
        RAISE EXCEPTION 'ent_exa_ceremonie : transition ou modification impossible' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_ceremonie_garde_trg ON public.ent_exa_ceremonie;
CREATE TRIGGER ent_exa_ceremonie_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_ceremonie
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_ceremonie_garde();

-- Invité : jamais supprimé ; seuls l'accord et la présence se modifient.
CREATE OR REPLACE FUNCTION public.ent_exa_ceremonie_invite_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_exa_ceremonie_invite : un invité ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.ceremonie_id IS DISTINCT FROM OLD.ceremonie_id
       OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id OR NEW.ajoute_par IS DISTINCT FROM OLD.ajoute_par OR NEW.ajoute_le IS DISTINCT FROM OLD.ajoute_le THEN
        RAISE EXCEPTION 'ent_exa_ceremonie_invite : l''identité d''un invité ne change pas' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_ceremonie_invite_garde_trg ON public.ent_exa_ceremonie_invite;
CREATE TRIGGER ent_exa_ceremonie_invite_garde_trg BEFORE UPDATE OR DELETE ON public.ent_exa_ceremonie_invite
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_ceremonie_invite_garde();

-- Opposition : jamais supprimée ; seule la levée s'écrit, une fois.
CREATE OR REPLACE FUNCTION public.ent_exa_ceremonie_opposition_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_exa_ceremonie_opposition : une opposition ne se supprime pas, elle se lève' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.ceremonie_id IS DISTINCT FROM OLD.ceremonie_id
       OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id OR NEW.deposee_par IS DISTINCT FROM OLD.deposee_par OR NEW.deposee_le IS DISTINCT FROM OLD.deposee_le
       OR (OLD.levee_le IS NOT NULL AND (NEW.levee_le IS DISTINCT FROM OLD.levee_le OR NEW.levee_par IS DISTINCT FROM OLD.levee_par)) THEN
        RAISE EXCEPTION 'ent_exa_ceremonie_opposition : seule la levée s''écrit, une fois' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_ceremonie_opposition_garde_trg ON public.ent_exa_ceremonie_opposition;
CREATE TRIGGER ent_exa_ceremonie_opposition_garde_trg BEFORE UPDATE OR DELETE ON public.ent_exa_ceremonie_opposition
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_ceremonie_opposition_garde();

SELECT public.ent_rls_poser(ARRAY['ent_exa_ceremonie', 'ent_exa_ceremonie_invite', 'ent_exa_ceremonie_opposition']);
