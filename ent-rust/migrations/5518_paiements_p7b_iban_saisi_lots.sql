-- 5518 — Socle 25 (paiements), lot P7b : IBAN de remboursement **saisi** par le payeur et signé par passkey, et **lot de
-- virements sortants** (pain.001) à double validation. Complète 5510 (crédits et remboursements). Plage 5500–5599.
--
-- * IBAN saisi : contrôlé modulo 97, chiffré, empreinte HMAC ; il n'est utilisable qu'une fois **signé** par le payeur du foyer
--   (passkey, preuve en ajout seul, recalculable). L'IBAN d'un autre foyer est refusé côté service.
-- * Lot : regroupe des remboursements **validés par virement** ; même moteur de double validation que le lot de paiement du
--   socle 48 (préparateur ≠ premier valideur ≠ second valideur) ; le fichier pain.001 est scellé et relu à l'identique.
-- Aucun JSON, aucun CASCADE, RLS posée par `ent_rls_poser`.

CREATE TABLE IF NOT EXISTS public.ent_pay_iban_saisi (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    foyer_id UUID NOT NULL REFERENCES public.ent_foyer (id),
    payeur_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    iban TEXT NOT NULL,
    bic TEXT,
    titulaire TEXT NOT NULL,
    iban_empreinte TEXT NOT NULL CHECK (length(iban_empreinte) = 64),
    iban_masque TEXT NOT NULL CHECK (length(iban_masque) BETWEEN 4 AND 60),
    preuve_id UUID,
    signe_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_pay_iban_saisi_signe_chk CHECK ((preuve_id IS NULL) = (signe_le IS NULL))
);
CREATE INDEX IF NOT EXISTS ent_pay_iban_saisi_foyer_idx ON public.ent_pay_iban_saisi (etablissement_id, foyer_id, cree_le DESC);
CREATE INDEX IF NOT EXISTS ent_pay_iban_saisi_empreinte_idx ON public.ent_pay_iban_saisi (etablissement_id, iban_empreinte);

-- Seule la signature se pose, une fois ; jamais de suppression.
CREATE OR REPLACE FUNCTION public.ent_pay_iban_saisi_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_pay_iban_saisi : suppression interdite' USING ERRCODE = '23514';
    END IF;
    IF OLD.preuve_id IS NOT NULL
       OR NEW.id <> OLD.id OR NEW.etablissement_id <> OLD.etablissement_id OR NEW.foyer_id <> OLD.foyer_id
       OR NEW.payeur_user_id <> OLD.payeur_user_id OR NEW.iban <> OLD.iban OR NEW.bic IS DISTINCT FROM OLD.bic
       OR NEW.titulaire <> OLD.titulaire OR NEW.iban_empreinte <> OLD.iban_empreinte OR NEW.iban_masque <> OLD.iban_masque THEN
        RAISE EXCEPTION 'ent_pay_iban_saisi : seule la signature se pose, une fois' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_pay_iban_saisi_garde_trg ON public.ent_pay_iban_saisi;
CREATE TRIGGER ent_pay_iban_saisi_garde_trg BEFORE UPDATE OR DELETE ON public.ent_pay_iban_saisi
    FOR EACH ROW EXECUTE FUNCTION public.ent_pay_iban_saisi_garde();

-- ── Signature par passkey (preuve en ajout seul) ────────────────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_pay_signature_defi (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    objet_type TEXT NOT NULL CHECK (objet_type IN ('iban_remboursement')),
    objet_id UUID NOT NULL,
    signataire_user_id UUID NOT NULL,
    texte_version TEXT NOT NULL CHECK (length(texte_version) BETWEEN 1 AND 40),
    texte_sha256 TEXT NOT NULL CHECK (texte_sha256 ~ '^[0-9a-f]{64}$'),
    intention_texte TEXT NOT NULL,
    intention_sha256 TEXT NOT NULL,
    nonce TEXT NOT NULL,
    defi_webauthn TEXT NOT NULL,
    etat_webauthn TEXT NOT NULL,
    lien_sha256 TEXT NOT NULL,
    expire_le TIMESTAMPTZ NOT NULL,
    consomme_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS ent_pay_signature_defi_objet_idx ON public.ent_pay_signature_defi (etablissement_id, objet_type, objet_id);

CREATE TABLE IF NOT EXISTS public.ent_pay_signature_preuve (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    objet_type TEXT NOT NULL CHECK (objet_type IN ('iban_remboursement')),
    objet_id UUID NOT NULL,
    signataire_user_id UUID NOT NULL,
    texte_version TEXT NOT NULL CHECK (length(texte_version) BETWEEN 1 AND 40),
    -- Texte exact présenté (IBAN masqué ; l'empreinte HMAC entre dans le haché) et son haché.
    texte_signe TEXT NOT NULL,
    texte_sha256 TEXT NOT NULL CHECK (texte_sha256 ~ '^[0-9a-f]{64}$'),
    intention_sha256 TEXT NOT NULL CHECK (intention_sha256 ~ '^[0-9a-f]{64}$'),
    lien_sha256 TEXT NOT NULL CHECK (lien_sha256 ~ '^[0-9a-f]{64}$'),
    nonce TEXT NOT NULL,
    defi_webauthn TEXT NOT NULL,
    credential_id TEXT NOT NULL,
    client_data TEXT NOT NULL,
    authenticator_data TEXT NOT NULL,
    assertion_signature TEXT NOT NULL,
    signe_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS ent_pay_signature_preuve_objet_idx ON public.ent_pay_signature_preuve (etablissement_id, objet_type, objet_id);

CREATE OR REPLACE FUNCTION public.ent_pay_signature_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION '% : ajout seul (preuve de signature)', TG_TABLE_NAME USING ERRCODE = '23514';
END;
$$;
DROP TRIGGER IF EXISTS ent_pay_signature_preuve_ajout_seul_trg ON public.ent_pay_signature_preuve;
CREATE TRIGGER ent_pay_signature_preuve_ajout_seul_trg BEFORE UPDATE OR DELETE ON public.ent_pay_signature_preuve
    FOR EACH ROW EXECUTE FUNCTION public.ent_pay_signature_ajout_seul();

-- ── Lot de virements sortants ───────────────────────────────────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_pay_lot_remboursement (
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
    annule_par_user_id UUID,
    -- Déclaration explicite faite à l'annulation d'un lot dont le fichier avait été produit (PA-07).
    annule_fichier_non_depose BOOLEAN NOT NULL DEFAULT false,
    neutralise BOOLEAN NOT NULL DEFAULT false,
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_pay_lot_remboursement_numero_uq UNIQUE (etablissement_id, numero),
    -- PA-07 : un lot dont le fichier est produit ne s'annule (et ses remboursements ne repartent dans un autre lot) que sur
    -- déclaration « fichier non déposé » ; sinon la famille serait payée deux fois. La neutralisation à la restauration en est exemptée.
    CONSTRAINT ent_pay_lot_remboursement_annul_chk CHECK (
        etat <> 'annule' OR genere_le IS NULL OR neutralise OR (annule_fichier_non_depose AND annule_motif IS NOT NULL)),
    -- R-CG23 : le préparateur ne valide pas son propre lot, et la seconde validation est celle d'une autre personne.
    CONSTRAINT ent_pay_lot_remboursement_valideurs_chk CHECK (
        (valide_1_par_user_id IS NULL OR valide_1_par_user_id <> prepare_par_user_id)
        AND (valide_2_par_user_id IS NULL OR (valide_2_par_user_id <> prepare_par_user_id AND valide_2_par_user_id IS DISTINCT FROM valide_1_par_user_id)))
);

ALTER TABLE public.ent_pay_remboursement ADD COLUMN IF NOT EXISTS iban_saisi_id UUID REFERENCES public.ent_pay_iban_saisi (id);
ALTER TABLE public.ent_pay_remboursement ADD COLUMN IF NOT EXISTS lot_id UUID REFERENCES public.ent_pay_lot_remboursement (id);
-- Empreinte HMAC du compte de destination, figée à la préparation du lot : un avenant au mandat ne change pas le compte payé.
ALTER TABLE public.ent_pay_remboursement ADD COLUMN IF NOT EXISTS iban_fige_empreinte TEXT CHECK (iban_fige_empreinte IS NULL OR length(iban_fige_empreinte) BETWEEN 16 AND 128);
ALTER TABLE public.ent_pay_remboursement ADD COLUMN IF NOT EXISTS end_to_end_id TEXT CHECK (end_to_end_id IS NULL OR length(end_to_end_id) <= 35);
CREATE INDEX IF NOT EXISTS ent_pay_remboursement_lot_idx ON public.ent_pay_remboursement (etablissement_id, lot_id) WHERE lot_id IS NOT NULL;

-- Un virement part vers l'IBAN d'un mandat actif **ou** vers un IBAN saisi et signé ; jamais les deux.
ALTER TABLE public.ent_pay_remboursement DROP CONSTRAINT IF EXISTS ent_pay_remboursement_mandat_chk;
ALTER TABLE public.ent_pay_remboursement ADD CONSTRAINT ent_pay_remboursement_mandat_chk
    CHECK ((mode = 'virement') = (mandat_id IS NOT NULL OR iban_saisi_id IS NOT NULL) AND (mandat_id IS NULL OR iban_saisi_id IS NULL));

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
             WHERE id = NEW.iban_saisi_id AND foyer_id = NEW.foyer_id AND etablissement_id = NEW.etablissement_id AND preuve_id IS NOT NULL;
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
    RETURN NEW;
END;
$$;

SELECT public.ent_rls_poser(ARRAY['ent_pay_iban_saisi', 'ent_pay_signature_defi', 'ent_pay_signature_preuve', 'ent_pay_lot_remboursement']);
