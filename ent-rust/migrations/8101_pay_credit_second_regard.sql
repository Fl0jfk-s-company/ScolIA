-- 8101 — Crédit saisi à la main : second regard avant d'être imputable ou remboursable. Versement des excédents et des
-- primes de bourse par un crédit du foyer (socle 26), un seul par source.
ALTER TABLE public.ent_pay_credit ADD COLUMN IF NOT EXISTS second_regard_requis BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE public.ent_pay_credit ADD COLUMN IF NOT EXISTS valide_par UUID REFERENCES public.ent_user (id);
ALTER TABLE public.ent_pay_credit ADD COLUMN IF NOT EXISTS valide_le TIMESTAMPTZ;
ALTER TABLE public.ent_pay_credit ADD COLUMN IF NOT EXISTS source_bourse_id UUID;
ALTER TABLE public.ent_pay_credit ADD COLUMN IF NOT EXISTS source_prime_id UUID;
CREATE UNIQUE INDEX IF NOT EXISTS ent_pay_credit_bourse_uq ON public.ent_pay_credit (etablissement_id, source_bourse_id) WHERE source_bourse_id IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS ent_pay_credit_prime_uq ON public.ent_pay_credit (etablissement_id, source_prime_id) WHERE source_prime_id IS NOT NULL;

CREATE OR REPLACE FUNCTION public.ent_pay_credit_second_regard() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        NEW.second_regard_requis := NEW.origine IN ('excedent_bourse', 'excedent_voyage', 'caution', 'depart');
        NEW.valide_par := NULL;
        NEW.valide_le := NULL;
        RETURN NEW;
    END IF;
    IF NEW.second_regard_requis IS DISTINCT FROM OLD.second_regard_requis
       OR NEW.source_bourse_id IS DISTINCT FROM OLD.source_bourse_id OR NEW.source_prime_id IS DISTINCT FROM OLD.source_prime_id
       OR (OLD.valide_le IS NOT NULL AND (NEW.valide_le IS DISTINCT FROM OLD.valide_le OR NEW.valide_par IS DISTINCT FROM OLD.valide_par)) THEN
        RAISE EXCEPTION 'ent_pay_credit : la validation et la source ne changent pas' USING ERRCODE = '23514';
    END IF;
    IF NEW.valide_par IS NOT NULL AND NEW.valide_par = NEW.cree_par THEN
        RAISE EXCEPTION 'ent_pay_credit : le second regard est celui d''une autre personne' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_pay_credit_second_regard_trg ON public.ent_pay_credit;
CREATE TRIGGER ent_pay_credit_second_regard_trg BEFORE INSERT OR UPDATE ON public.ent_pay_credit
    FOR EACH ROW EXECUTE FUNCTION public.ent_pay_credit_second_regard();

CREATE OR REPLACE FUNCTION public.ent_pay_credit_mouvement_second_regard() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF NEW.type IN ('imputation', 'remboursement') AND EXISTS (SELECT 1 FROM public.ent_pay_credit c
            WHERE c.etablissement_id = NEW.etablissement_id AND c.id = NEW.credit_id AND c.second_regard_requis AND c.valide_le IS NULL) THEN
        RAISE EXCEPTION 'ent_pay_credit_mouvement : ce crédit saisi à la main attend un second regard' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_pay_credit_mouvement_second_regard_trg ON public.ent_pay_credit_mouvement;
CREATE TRIGGER ent_pay_credit_mouvement_second_regard_trg BEFORE INSERT ON public.ent_pay_credit_mouvement
    FOR EACH ROW EXECUTE FUNCTION public.ent_pay_credit_mouvement_second_regard();
