-- 2776 — Socle 38 examens, EXA-422 « erratum reçu en salle » (`38_EXAMENS.md` §20.10 ; réserve 2776).
--
-- 1. `ent_exa_erratum` : une correction du sujet communiquée en cours d'épreuve (« question 3 : lire 12 et non 21 »).
--    Rédigée par la gestion, numérotée par épreuve, jamais modifiée ni supprimée : une erreur de l'erratum se corrige par un
--    nouvel erratum. Aucune donnée de candidat.
-- 2. `ent_exa_erratum_lu` : l'accusé de lecture d'une personne affectée à une salle de l'épreuve (une seule fois par personne).
--    Il dit à la gestion qui a reçu l'erratum en salle, sans rien dire du contenu des copies.
-- Additive et rejouable ; fonctions à `search_path` fixé ; RLS par `ent_rls_poser` ; aucune colonne JSON.

CREATE TABLE IF NOT EXISTS public.ent_exa_erratum (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    epreuve_id UUID NOT NULL,
    numero SMALLINT NOT NULL CHECK (numero BETWEEN 1 AND 99),
    texte TEXT NOT NULL CHECK (char_length(btrim(texte)) BETWEEN 1 AND 600),
    publie_par UUID NOT NULL,
    publie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_erratum_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_erratum_numero_uq UNIQUE (etablissement_id, epreuve_id, numero),
    CONSTRAINT ent_exa_erratum_epreuve_fk FOREIGN KEY (etablissement_id, epreuve_id)
        REFERENCES public.ent_exa_epreuve (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_exa_erratum_lu (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    erratum_id UUID NOT NULL,
    user_id UUID NOT NULL,
    lu_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_erratum_lu_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_erratum_lu_personne_uq UNIQUE (etablissement_id, erratum_id, user_id),
    CONSTRAINT ent_exa_erratum_lu_erratum_fk FOREIGN KEY (etablissement_id, erratum_id)
        REFERENCES public.ent_exa_erratum (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_exa_erratum_lu_user_idx ON public.ent_exa_erratum_lu (etablissement_id, user_id);

-- Un erratum ne s'écrit que sur une épreuve prévue ; aucun des deux registres ne se modifie ni ne se supprime.
CREATE OR REPLACE FUNCTION public.ent_exa_erratum_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_etat TEXT;
BEGIN
    IF TG_OP <> 'INSERT' THEN
        RAISE EXCEPTION 'ent_exa_erratum : un erratum ne se modifie ni ne se supprime (publier un nouvel erratum)' USING ERRCODE = '23514';
    END IF;
    SELECT etat INTO v_etat FROM public.ent_exa_epreuve WHERE etablissement_id = NEW.etablissement_id AND id = NEW.epreuve_id;
    IF v_etat IS DISTINCT FROM 'prevue' THEN
        RAISE EXCEPTION 'ent_exa_erratum : l''épreuve n''est plus prévue' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_erratum_garde_trg ON public.ent_exa_erratum;
CREATE TRIGGER ent_exa_erratum_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_erratum
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_erratum_garde();

CREATE OR REPLACE FUNCTION public.ent_exa_erratum_lu_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP <> 'INSERT' THEN
        RAISE EXCEPTION 'ent_exa_erratum_lu : un accusé de lecture ne se modifie ni ne se supprime' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_erratum_lu_garde_trg ON public.ent_exa_erratum_lu;
CREATE TRIGGER ent_exa_erratum_lu_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_erratum_lu
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_erratum_lu_garde();

SELECT public.ent_rls_poser(ARRAY['ent_exa_erratum', 'ent_exa_erratum_lu']);
