-- 5510 — Socle 25 (paiements), lot P7 « remboursements et crédits » (`25_PAIEMENTS.md` §11 ; CF-69). Plage 5500–5599 : 5510 est
-- réservé à P7.
--
-- Un **crédit** naît d'un trop-perçu (règlement non imputé), d'un avoir non imputé, ou d'un excédent saisi par la
-- comptabilité (bourse, voyage, caution, départ). Il devient une **proposition de remboursement** (jamais un virement
-- automatique) : le payeur choisit de se faire rembourser par virement (IBAN du mandat actif, ou IBAN saisi par lui, contrôlé
-- modulo 97 et **signé par passkey**), par chèque (cas rare) ou d'imputer le crédit sur une pièce à venir de **son** foyer.
-- Les virements partent dans un **lot sortant** pain.001 qui suit les mêmes règles de double validation que le lot de
-- paiement du socle 48 (CG7a : préparateur ≠ valideur ≠ second valideur, seuil de lot, réauthentification).
-- IBAN chiffré (colonnes déclarées dans `champs_chiffres`), jamais en clair en base ni en journal. Aucun JSON, aucun CASCADE.

CREATE TABLE IF NOT EXISTS public.ent_fin_lot_remboursement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    numero TEXT NOT NULL CHECK (length(numero) BETWEEN 1 AND 35),
    etat TEXT NOT NULL DEFAULT 'brouillon' CHECK (etat IN ('brouillon', 'a_valider', 'valide', 'genere', 'remis', 'annule')),
    date_execution DATE NOT NULL,
    total_centimes BIGINT NOT NULL CHECK (total_centimes > 0),
    nb_paiements INTEGER NOT NULL CHECK (nb_paiements > 0),
    double_validation BOOLEAN NOT NULL DEFAULT false,
    emetteur_id UUID NOT NULL,
    prepare_par_user_id UUID NOT NULL,
    prepare_le TIMESTAMPTZ NOT NULL,
    soumis_le TIMESTAMPTZ,
    valide_1_par_user_id UUID,
    valide_1_le TIMESTAMPTZ,
    valide_2_par_user_id UUID,
    valide_2_le TIMESTAMPTZ,
    genere_le TIMESTAMPTZ,
    message_id TEXT,
    cree_dt_tm TEXT,
    fichier_chiffre TEXT,
    fichier_sha256 TEXT CHECK (fichier_sha256 IS NULL OR fichier_sha256 ~ '^[0-9a-f]{64}$'),
    remis_le TIMESTAMPTZ,
    reference_remise TEXT CHECK (reference_remise IS NULL OR length(reference_remise) <= 80),
    annule_motif TEXT CHECK (annule_motif IS NULL OR length(annule_motif) <= 300),
    annule_le TIMESTAMPTZ,
    neutralise BOOLEAN NOT NULL DEFAULT false,
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_fin_lot_remboursement_numero_uq UNIQUE (etablissement_id, numero),
    CONSTRAINT ent_fin_lot_remboursement_etab_id_uq UNIQUE (etablissement_id, id),
    -- R-CG23 : le préparateur ne valide pas son propre lot, et la seconde validation est celle d'une autre personne.
    CONSTRAINT ent_fin_lot_remboursement_valideurs_chk CHECK (
        (valide_1_par_user_id IS NULL OR valide_1_par_user_id <> prepare_par_user_id)
        AND (valide_2_par_user_id IS NULL OR (valide_2_par_user_id <> prepare_par_user_id AND valide_2_par_user_id IS DISTINCT FROM valide_1_par_user_id)))
);

CREATE TABLE IF NOT EXISTS public.ent_fin_remboursement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    foyer_id UUID NOT NULL,
    source TEXT NOT NULL CHECK (source IN ('reglement', 'avoir', 'manuel')),
    source_id UUID,
    motif_credit TEXT NOT NULL CHECK (motif_credit IN ('trop_percu', 'avoir_non_impute', 'excedent_bourse', 'excedent_voyage', 'caution', 'depart')),
    -- Justification d'un crédit saisi à la main (obligatoire : rien ne naît de rien).
    justification TEXT CHECK (justification IS NULL OR length(btrim(justification)) BETWEEN 1 AND 300),
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0 AND montant_centimes <= 100000000),
    etat TEXT NOT NULL DEFAULT 'propose' CHECK (etat IN ('propose', 'accepte', 'en_lot', 'verse', 'impute', 'annule', 'refuse')),
    mode TEXT CHECK (mode IS NULL OR mode IN ('virement', 'cheque', 'imputation')),
    choisi_par UUID,
    choisi_le TIMESTAMPTZ,
    iban_origine TEXT CHECK (iban_origine IS NULL OR iban_origine IN ('mandat', 'saisi')),
    mandat_id UUID,
    iban TEXT,
    bic TEXT,
    titulaire TEXT,
    iban_empreinte TEXT,
    preuve_id UUID,
    facture_cible_id UUID,
    lot_id UUID,
    end_to_end_id TEXT CHECK (end_to_end_id IS NULL OR length(end_to_end_id) <= 35),
    reference_versement TEXT CHECK (reference_versement IS NULL OR length(reference_versement) <= 80),
    motif_etat TEXT CHECK (motif_etat IS NULL OR length(motif_etat) <= 300),
    propose_par UUID,
    propose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    etat_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_fin_remboursement_foyer_fk FOREIGN KEY (etablissement_id, foyer_id)
        REFERENCES public.ent_foyer (etablissement_id, id),
    CONSTRAINT ent_fin_remboursement_lot_fk FOREIGN KEY (etablissement_id, lot_id)
        REFERENCES public.ent_fin_lot_remboursement (etablissement_id, id),
    CONSTRAINT ent_fin_remboursement_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_fin_remboursement_source_chk CHECK ((source = 'manuel') = (source_id IS NULL)),
    CONSTRAINT ent_fin_remboursement_manuel_chk CHECK (source <> 'manuel' OR (justification IS NOT NULL AND motif_credit NOT IN ('trop_percu', 'avoir_non_impute'))),
    -- Un virement porte un IBAN chiffré, son empreinte et son origine ; un IBAN saisi porte la preuve de signature.
    CONSTRAINT ent_fin_remboursement_virement_chk CHECK (
        mode IS DISTINCT FROM 'virement' OR etat IN ('propose', 'annule', 'refuse')
        OR (iban IS NOT NULL AND iban_empreinte IS NOT NULL AND titulaire IS NOT NULL AND iban_origine IS NOT NULL)),
    CONSTRAINT ent_fin_remboursement_saisi_chk CHECK (
        iban_origine IS DISTINCT FROM 'saisi' OR etat IN ('propose', 'annule', 'refuse') OR preuve_id IS NOT NULL),
    CONSTRAINT ent_fin_remboursement_impute_chk CHECK (etat <> 'impute' OR (mode = 'imputation' AND facture_cible_id IS NOT NULL)),
    CONSTRAINT ent_fin_remboursement_lot_chk CHECK ((lot_id IS NULL OR etat IN ('en_lot', 'verse')) AND (etat <> 'en_lot' OR lot_id IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS ent_fin_remboursement_foyer_idx ON public.ent_fin_remboursement (etablissement_id, foyer_id, etat);
CREATE INDEX IF NOT EXISTS ent_fin_remboursement_source_idx ON public.ent_fin_remboursement (etablissement_id, source, source_id);
CREATE INDEX IF NOT EXISTS ent_fin_remboursement_lot_idx ON public.ent_fin_remboursement (etablissement_id, lot_id) WHERE lot_id IS NOT NULL;

-- Garde : jamais de suppression ; un remboursement versé ou imputé ne change plus ; les coordonnées bancaires, une fois
-- acceptées, ne se modifient pas (nouvelle proposition) ; le montant ne change jamais.
CREATE OR REPLACE FUNCTION public.ent_fin_remboursement_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_fin_remboursement : suppression interdite (historique financier)' USING ERRCODE = '23514';
    END IF;
    IF NEW.montant_centimes <> OLD.montant_centimes OR NEW.foyer_id <> OLD.foyer_id OR NEW.source <> OLD.source
       OR NEW.source_id IS DISTINCT FROM OLD.source_id THEN
        RAISE EXCEPTION 'ent_fin_remboursement : montant, foyer et source ne changent jamais' USING ERRCODE = '23514';
    END IF;
    IF OLD.etat IN ('verse', 'impute', 'annule', 'refuse') AND NEW.etat <> OLD.etat THEN
        RAISE EXCEPTION 'ent_fin_remboursement : un remboursement % ne change plus d''état', OLD.etat USING ERRCODE = '23514';
    END IF;
    IF OLD.etat IN ('accepte', 'en_lot') AND (NEW.iban IS DISTINCT FROM OLD.iban OR NEW.iban_empreinte IS DISTINCT FROM OLD.iban_empreinte) THEN
        RAISE EXCEPTION 'ent_fin_remboursement : l''IBAN d''un remboursement accepté ne change pas' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_fin_remboursement_garde_trg ON public.ent_fin_remboursement;
CREATE TRIGGER ent_fin_remboursement_garde_trg BEFORE UPDATE OR DELETE ON public.ent_fin_remboursement
    FOR EACH ROW EXECUTE FUNCTION public.ent_fin_remboursement_garde();

-- Un lot remis ou annulé ne change plus ; un lot n'est jamais supprimé.
CREATE OR REPLACE FUNCTION public.ent_fin_lot_remboursement_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_fin_lot_remboursement : suppression interdite' USING ERRCODE = '23514';
    END IF;
    IF OLD.etat IN ('remis', 'annule') AND NEW.etat <> OLD.etat THEN
        RAISE EXCEPTION 'ent_fin_lot_remboursement : un lot % ne change plus d''état', OLD.etat USING ERRCODE = '23514';
    END IF;
    IF NEW.total_centimes <> OLD.total_centimes OR NEW.numero <> OLD.numero THEN
        RAISE EXCEPTION 'ent_fin_lot_remboursement : numéro et total ne changent jamais' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_fin_lot_remboursement_garde_trg ON public.ent_fin_lot_remboursement;
CREATE TRIGGER ent_fin_lot_remboursement_garde_trg BEFORE UPDATE OR DELETE ON public.ent_fin_lot_remboursement
    FOR EACH ROW EXECUTE FUNCTION public.ent_fin_lot_remboursement_garde();

SELECT public.ent_rls_poser(ARRAY['ent_fin_lot_remboursement', 'ent_fin_remboursement']);
