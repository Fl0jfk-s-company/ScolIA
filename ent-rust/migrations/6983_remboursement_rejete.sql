-- Un remboursement remis que la banque rejette (compte clos, IBAN refusé, chèque retourné) : état final « rejete »,
-- date, motif et auteur ; le montant revient au crédit de la famille par un mouvement de restitution (5510).
ALTER TABLE public.ent_pay_remboursement ADD COLUMN IF NOT EXISTS rejete_le DATE;
ALTER TABLE public.ent_pay_remboursement ADD COLUMN IF NOT EXISTS rejete_par UUID REFERENCES public.ent_user (id);
ALTER TABLE public.ent_pay_remboursement ADD COLUMN IF NOT EXISTS motif_rejet TEXT
    CHECK (motif_rejet IS NULL OR length(btrim(motif_rejet)) BETWEEN 1 AND 300);
ALTER TABLE public.ent_pay_remboursement DROP CONSTRAINT IF EXISTS ent_pay_remboursement_statut_check;
ALTER TABLE public.ent_pay_remboursement ADD CONSTRAINT ent_pay_remboursement_statut_check
    CHECK (statut IN ('a_valider', 'attente_seconde_validation', 'valide', 'remis', 'execute', 'annule', 'rejete'));
ALTER TABLE public.ent_pay_remboursement DROP CONSTRAINT IF EXISTS ent_pay_remboursement_rejet_chk;
ALTER TABLE public.ent_pay_remboursement ADD CONSTRAINT ent_pay_remboursement_rejet_chk
    CHECK ((statut = 'rejete') = (rejete_le IS NOT NULL AND rejete_par IS NOT NULL AND motif_rejet IS NOT NULL));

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
    -- Rejet de la banque : seulement après la remise (ou une exécution constatée trop tôt), et définitif.
    IF NEW.statut = 'rejete' AND OLD.statut NOT IN ('remis', 'execute') THEN
        RAISE EXCEPTION 'ent_pay_remboursement : la banque ne rejette qu''un remboursement remis' USING ERRCODE = '23514';
    END IF;
    IF OLD.statut IN ('annule', 'rejete') OR (OLD.statut = 'execute' AND NEW.statut <> 'rejete') THEN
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
