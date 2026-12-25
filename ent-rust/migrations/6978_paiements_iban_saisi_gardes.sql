-- 6978 — Socle 25, R-P28 : les virements vers un IBAN saisi (5518) suivent les mêmes gardes que ceux vers un mandat.
--
-- * Un IBAN déclaré se retire (`revoque_le`) : le payeur le fait seul, une fois, et plus aucun virement n'y part.
-- * Le délai de 48 h d'un compte récent vaut aussi pour les lots de virements, garanti par la base.

ALTER TABLE public.ent_pay_iban_saisi
    ADD COLUMN IF NOT EXISTS revoque_le TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS revoque_par UUID;
ALTER TABLE public.ent_pay_iban_saisi DROP CONSTRAINT IF EXISTS ent_pay_iban_saisi_revoque_chk;
ALTER TABLE public.ent_pay_iban_saisi ADD CONSTRAINT ent_pay_iban_saisi_revoque_chk
    CHECK ((revoque_le IS NULL) = (revoque_par IS NULL));

-- La signature se pose une fois, le retrait aussi ; rien d'autre ne change et rien ne se supprime.
CREATE OR REPLACE FUNCTION public.ent_pay_iban_saisi_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_pay_iban_saisi : suppression interdite' USING ERRCODE = '23514';
    END IF;
    IF OLD.revoque_le IS NOT NULL
       OR (OLD.preuve_id IS NOT NULL
           AND (NEW.preuve_id IS DISTINCT FROM OLD.preuve_id OR NEW.signe_le IS DISTINCT FROM OLD.signe_le OR NEW.revoque_le IS NULL))
       OR NEW.id <> OLD.id OR NEW.etablissement_id <> OLD.etablissement_id OR NEW.foyer_id <> OLD.foyer_id
       OR NEW.payeur_user_id <> OLD.payeur_user_id OR NEW.iban <> OLD.iban OR NEW.bic IS DISTINCT FROM OLD.bic
       OR NEW.titulaire <> OLD.titulaire OR NEW.iban_empreinte <> OLD.iban_empreinte OR NEW.iban_masque <> OLD.iban_masque THEN
        RAISE EXCEPTION 'ent_pay_iban_saisi : seuls la signature et le retrait se posent, une fois' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;

CREATE OR REPLACE FUNCTION public.ent_pay_remboursement_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE v_foyer UUID; v_statut TEXT; v_lot TEXT;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_pay_remboursement : suppression interdite' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'INSERT' THEN
        SELECT foyer_id INTO v_foyer FROM public.ent_pay_credit WHERE id = NEW.credit_id;
        IF NOT FOUND OR v_foyer <> NEW.foyer_id THEN
            RAISE EXCEPTION 'ent_pay_remboursement : le foyer est celui du crédit' USING ERRCODE = '23514';
        END IF;
        IF NEW.mandat_id IS NOT NULL THEN
            SELECT statut INTO v_statut FROM public.ent_fac_sepa_mandat WHERE id = NEW.mandat_id AND foyer_id = NEW.foyer_id AND etablissement_id = NEW.etablissement_id;
            IF NOT FOUND OR v_statut <> 'actif' THEN
                RAISE EXCEPTION 'ent_pay_remboursement : le virement part vers l''IBAN d''un mandat actif du même foyer' USING ERRCODE = '23514';
            END IF;
        END IF;
        IF NEW.iban_saisi_id IS NOT NULL THEN
            PERFORM 1 FROM public.ent_pay_iban_saisi
             WHERE id = NEW.iban_saisi_id AND foyer_id = NEW.foyer_id AND etablissement_id = NEW.etablissement_id AND preuve_id IS NOT NULL
               AND revoque_le IS NULL;
            IF NOT FOUND THEN
                RAISE EXCEPTION 'ent_pay_remboursement : le virement part vers un IBAN signé du même foyer' USING ERRCODE = '23514';
            END IF;
        END IF;
        RETURN NEW;
    END IF;
    IF OLD.statut IN ('execute', 'annule') THEN
        RAISE EXCEPTION 'ent_pay_remboursement : un remboursement % ne change plus', OLD.statut USING ERRCODE = '23514';
    END IF;
    IF NEW.id <> OLD.id OR NEW.etablissement_id <> OLD.etablissement_id OR NEW.numero <> OLD.numero OR NEW.credit_id <> OLD.credit_id
       OR NEW.foyer_id <> OLD.foyer_id OR NEW.montant_centimes <> OLD.montant_centimes OR NEW.mode <> OLD.mode
       OR NEW.mandat_id IS DISTINCT FROM OLD.mandat_id OR NEW.iban_saisi_id IS DISTINCT FROM OLD.iban_saisi_id
       OR NEW.demande_par <> OLD.demande_par
       OR NEW.seuil_seconde_validation_centimes <> OLD.seuil_seconde_validation_centimes THEN
        RAISE EXCEPTION 'ent_pay_remboursement : seules les validations, le lot, la remise et l''exécution évoluent' USING ERRCODE = '23514';
    END IF;
    -- Un remboursement au lot ne s'annule pas (virement sans crédit) : traiter le lot d'abord.
    IF NEW.statut = 'annule' AND NEW.lot_id IS NOT NULL THEN
        RAISE EXCEPTION 'ent_pay_remboursement : un remboursement au lot ne s''annule pas, traiter le lot' USING ERRCODE = '23514';
    END IF;
    -- Le compte de destination se fige une fois au lot et ne se libère qu'avec le lot.
    IF NEW.iban_fige_empreinte IS DISTINCT FROM OLD.iban_fige_empreinte
       AND OLD.iban_fige_empreinte IS NOT NULL AND NEW.iban_fige_empreinte IS NOT NULL THEN
        RAISE EXCEPTION 'ent_pay_remboursement : le compte figé ne change pas' USING ERRCODE = '23514';
    END IF;
    -- Le lot ne se pose qu'une fois, sur un remboursement validé par virement, et ne se retire qu'avec l'annulation du lot.
    IF NEW.lot_id IS DISTINCT FROM OLD.lot_id THEN
        IF OLD.lot_id IS NULL AND (OLD.statut <> 'valide' OR NEW.mode <> 'virement') THEN
            RAISE EXCEPTION 'ent_pay_remboursement : seul un virement validé entre dans un lot' USING ERRCODE = '23514';
        END IF;
        IF OLD.lot_id IS NOT NULL THEN
            SELECT etat INTO v_lot FROM public.ent_pay_lot_remboursement WHERE id = OLD.lot_id;
            IF v_lot IS DISTINCT FROM 'annule' THEN
                RAISE EXCEPTION 'ent_pay_remboursement : un remboursement ne quitte son lot que par l''annulation du lot' USING ERRCODE = '23514';
            END IF;
        END IF;
    END IF;
    -- R-P28 : un compte récent attend 48 h après la première validation, au lot comme à la remise.
    IF NEW.remise_possible_le > now()
       AND ((NEW.lot_id IS NOT NULL AND OLD.lot_id IS NULL) OR (NEW.statut = 'remis' AND OLD.statut <> 'remis')) THEN
        RAISE EXCEPTION 'ent_pay_remboursement : compte bancaire récent, remise possible plus tard' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
