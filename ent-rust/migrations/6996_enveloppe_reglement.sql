-- 6996 — Socle 25 (paiements), lot P1b, suite : relier une enveloppe réceptionnée au règlement qui en découle.
--
-- La comptabilité compte l'enveloppe (5501), puis saisit le règlement imputé : sans lien, on ne sait plus dire de quelle
-- enveloppe vient un règlement, ni quelles enveloppes comptées attendent encore leur règlement. Le lien se pose une seule fois
-- (sauf règlement annulé depuis : le bon le remplace), sur une enveloppe réceptionnée ; un règlement ne vient que d'une enveloppe. Le reste de la ligne reste figé (garde 6995).

ALTER TABLE public.ent_fin_enveloppe ADD COLUMN IF NOT EXISTS reglement_id UUID;
ALTER TABLE public.ent_fin_enveloppe ADD COLUMN IF NOT EXISTS reglement_lie_le TIMESTAMPTZ;
ALTER TABLE public.ent_fin_enveloppe ADD COLUMN IF NOT EXISTS reglement_lie_par UUID;

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_fin_enveloppe_reglement_fk') THEN
        ALTER TABLE public.ent_fin_enveloppe
            ADD CONSTRAINT ent_fin_enveloppe_reglement_fk FOREIGN KEY (etablissement_id, reglement_id)
            REFERENCES public.ent_fin_reglement (etablissement_id, id);
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_fin_enveloppe_lien_chk') THEN
        ALTER TABLE public.ent_fin_enveloppe
            ADD CONSTRAINT ent_fin_enveloppe_lien_chk CHECK (
                (reglement_id IS NULL AND reglement_lie_le IS NULL AND reglement_lie_par IS NULL)
                OR (reglement_id IS NOT NULL AND reglement_lie_le IS NOT NULL AND reglement_lie_par IS NOT NULL
                    AND statut = 'receptionnee'));
    END IF;
END
$$;

CREATE UNIQUE INDEX IF NOT EXISTS ent_fin_enveloppe_reglement_uq
    ON public.ent_fin_enveloppe (etablissement_id, reglement_id) WHERE reglement_id IS NOT NULL;

CREATE OR REPLACE FUNCTION public.ent_fin_enveloppe_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_fin_enveloppe : une enveloppe ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'INSERT' THEN
        IF NEW.statut <> 'a_remettre' THEN
            RAISE EXCEPTION 'ent_fin_enveloppe : une enveloppe naît à remettre' USING ERRCODE = '23514';
        END IF;
        RETURN NEW;
    END IF;
    -- Lien au règlement : posé une fois (ou à la place d'un règlement annulé), sur une enveloppe réceptionnée, sans rien changer d'autre.
    IF OLD.statut = 'receptionnee' AND NEW.reglement_id IS NOT NULL
       AND (OLD.reglement_id IS NULL OR EXISTS (
            SELECT 1 FROM public.ent_fin_reglement_annulation a
             WHERE a.etablissement_id = OLD.etablissement_id AND a.reglement_id = OLD.reglement_id AND a.nature = 'erreur_saisie'))
       AND NEW.statut = 'receptionnee'
       AND NEW.id IS NOT DISTINCT FROM OLD.id AND NEW.etablissement_id IS NOT DISTINCT FROM OLD.etablissement_id
       AND NEW.compte_id IS NOT DISTINCT FROM OLD.compte_id AND NEW.moyen IS NOT DISTINCT FROM OLD.moyen
       AND NEW.depose_par IS NOT DISTINCT FROM OLD.depose_par
       AND NEW.montant_declare_centimes IS NOT DISTINCT FROM OLD.montant_declare_centimes
       AND NEW.montant_compte_centimes IS NOT DISTINCT FROM OLD.montant_compte_centimes
       AND NEW.motif_ecart IS NOT DISTINCT FROM OLD.motif_ecart
       AND NEW.numero_recu IS NOT DISTINCT FROM OLD.numero_recu AND NEW.recue_par IS NOT DISTINCT FROM OLD.recue_par
       AND NEW.recue_le IS NOT DISTINCT FROM OLD.recue_le
       AND NEW.receptionnee_par IS NOT DISTINCT FROM OLD.receptionnee_par
       AND NEW.receptionnee_le IS NOT DISTINCT FROM OLD.receptionnee_le THEN
        RETURN NEW;
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.compte_id IS DISTINCT FROM OLD.compte_id OR NEW.moyen IS DISTINCT FROM OLD.moyen
       OR NEW.depose_par IS DISTINCT FROM OLD.depose_par
       OR NEW.montant_declare_centimes IS DISTINCT FROM OLD.montant_declare_centimes
       OR NEW.numero_recu IS DISTINCT FROM OLD.numero_recu OR NEW.recue_par IS DISTINCT FROM OLD.recue_par
       OR NEW.recue_le IS DISTINCT FROM OLD.recue_le
       OR NEW.reglement_id IS DISTINCT FROM OLD.reglement_id
       OR OLD.statut <> 'a_remettre' OR NEW.statut NOT IN ('receptionnee', 'annulee') THEN
        RAISE EXCEPTION 'ent_fin_enveloppe : seule la réception ou l''annulation d''une enveloppe à remettre s''écrit'
            USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
