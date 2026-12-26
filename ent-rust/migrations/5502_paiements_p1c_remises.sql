-- 5502 — Socle 25 (paiements), lot P1c « bordereaux de remise de chèques » (`25_PAIEMENTS.md` §8, §15.5 ; PAY-160 ;
-- CF-60 pour la suite).
--
-- Une **remise** regroupe des règlements en chèque déposés ensemble en banque : un bordereau numéroté (nombre, total)
-- dont le contenu est figé. Un règlement n'est remis qu'une fois ; une fois remis, il ne s'annule plus par simple
-- contre-passation (il passera par une R-transaction, lot P4). Aucun JSON ; clés composites ; RLS ; garde SQL.

CREATE TABLE IF NOT EXISTS public.ent_fin_remise (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    numero INTEGER NOT NULL CHECK (numero > 0),
    nombre INTEGER NOT NULL CHECK (nombre BETWEEN 1 AND 500),
    total_centimes BIGINT NOT NULL CHECK (total_centimes > 0),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_fin_remise_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_fin_remise_numero_uq UNIQUE (etablissement_id, numero)
);

CREATE TABLE IF NOT EXISTS public.ent_fin_remise_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    remise_id UUID NOT NULL,
    reglement_id UUID NOT NULL,
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_fin_remise_ligne_remise_fk FOREIGN KEY (etablissement_id, remise_id)
        REFERENCES public.ent_fin_remise (etablissement_id, id),
    CONSTRAINT ent_fin_remise_ligne_reglement_fk FOREIGN KEY (etablissement_id, reglement_id)
        REFERENCES public.ent_fin_reglement (etablissement_id, id),
    -- Un chèque n'est remis qu'une fois.
    CONSTRAINT ent_fin_remise_ligne_reglement_uq UNIQUE (etablissement_id, reglement_id)
);
CREATE INDEX IF NOT EXISTS ent_fin_remise_ligne_remise_idx ON public.ent_fin_remise_ligne (etablissement_id, remise_id);

-- Ajout seul ; une ligne n'accepte qu'un règlement en chèque du même montant, et ne s'ajoute qu'à la remise du jour de
-- sa création (le bordereau est figé dès qu'il a été écrit : total et nombre doivent coller aux lignes à la fin de la
-- transaction, vérifié par la contrainte différée plus bas).
CREATE OR REPLACE FUNCTION public.ent_fin_remise_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_reg RECORD;
BEGIN
    IF TG_OP <> 'INSERT' THEN
        RAISE EXCEPTION '% : ajout seul', TG_TABLE_NAME USING ERRCODE = '23514';
    END IF;
    IF TG_TABLE_NAME = 'ent_fin_remise_ligne' THEN
        SELECT moyen, montant_centimes INTO v_reg FROM public.ent_fin_reglement
         WHERE etablissement_id = NEW.etablissement_id AND id = NEW.reglement_id;
        IF NOT FOUND OR v_reg.moyen <> 'cheque' OR v_reg.montant_centimes <> NEW.montant_centimes THEN
            RAISE EXCEPTION 'ent_fin_remise_ligne : seul un règlement en chèque, du même montant, se remet'
                USING ERRCODE = '23514';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_fin_remise_garde_trg ON public.ent_fin_remise;
CREATE TRIGGER ent_fin_remise_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_fin_remise
    FOR EACH ROW EXECUTE FUNCTION public.ent_fin_remise_garde();
DROP TRIGGER IF EXISTS ent_fin_remise_ligne_garde_trg ON public.ent_fin_remise_ligne;
CREATE TRIGGER ent_fin_remise_ligne_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_fin_remise_ligne
    FOR EACH ROW EXECUTE FUNCTION public.ent_fin_remise_garde();

-- Le bordereau est cohérent avec ses lignes (nombre et total) au moment de valider la transaction.
CREATE OR REPLACE FUNCTION public.ent_fin_remise_coherence() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_n BIGINT;
    v_t BIGINT;
BEGIN
    SELECT count(*), COALESCE(sum(montant_centimes), 0) INTO v_n, v_t FROM public.ent_fin_remise_ligne
     WHERE etablissement_id = NEW.etablissement_id AND remise_id = NEW.id;
    IF v_n <> NEW.nombre OR v_t <> NEW.total_centimes THEN
        RAISE EXCEPTION 'ent_fin_remise : le bordereau ne correspond pas à ses lignes' USING ERRCODE = '23514';
    END IF;
    RETURN NULL;
END;
$$;
DROP TRIGGER IF EXISTS ent_fin_remise_coherence_trg ON public.ent_fin_remise;
CREATE CONSTRAINT TRIGGER ent_fin_remise_coherence_trg AFTER INSERT ON public.ent_fin_remise
    DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION public.ent_fin_remise_coherence();

SELECT public.ent_rls_poser(ARRAY['ent_fin_remise', 'ent_fin_remise_ligne']);
