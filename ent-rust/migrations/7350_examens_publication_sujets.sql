-- 7350 — Socle 38 examens, EX7 (suite) : publication du sujet et du corrigé après l'épreuve (`38_EXAMENS.md` §9, EXA-179).
--
-- Le corrigé est une variante de plus ; la publication est portée par la version publiée (`publie_par`, `publie_le`) et ne
-- se pose que sur une version validée ou gelée. La fin de l'épreuve est vérifiée par le serveur. Additive et rejouable.

ALTER TABLE public.ent_exa_sujet DROP CONSTRAINT IF EXISTS ent_exa_sujet_variante_check;
ALTER TABLE public.ent_exa_sujet ADD CONSTRAINT ent_exa_sujet_variante_check
    CHECK (variante IN ('standard', 'agrandi', 'police_adaptee', 'braille', 'secours', 'corrige'));

ALTER TABLE public.ent_exa_sujet ADD COLUMN IF NOT EXISTS publie_par UUID;
ALTER TABLE public.ent_exa_sujet ADD COLUMN IF NOT EXISTS publie_le TIMESTAMPTZ;
ALTER TABLE public.ent_exa_sujet DROP CONSTRAINT IF EXISTS ent_exa_sujet_publie_chk;
ALTER TABLE public.ent_exa_sujet ADD CONSTRAINT ent_exa_sujet_publie_chk CHECK ((publie_par IS NULL) = (publie_le IS NULL));

CREATE OR REPLACE FUNCTION public.ent_exa_sujet_publication_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF NEW.publie_le IS NOT NULL AND NEW.publie_le IS DISTINCT FROM OLD.publie_le AND NEW.etat NOT IN ('valide', 'gele') THEN
        RAISE EXCEPTION 'ent_exa_sujet : seule une version validée ou gelée se publie' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_sujet_publication_trg ON public.ent_exa_sujet;
CREATE TRIGGER ent_exa_sujet_publication_trg BEFORE UPDATE ON public.ent_exa_sujet
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_sujet_publication_garde();
