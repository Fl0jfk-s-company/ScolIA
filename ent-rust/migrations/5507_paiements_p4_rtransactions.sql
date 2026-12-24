-- 5507 — Socle 25 (paiements), lot P4 « R-transactions » (`25_PAIEMENTS.md` §7.5 ; R-P4, R-P7, Q-F21). Aucun JSON, aucun CASCADE, RLS.
--
-- Une R-transaction (reject, return, refund, reversal, revocation) est un fait **ajouté**, jamais modifié ni supprimé :
-- une seule par prélèvement. Elle porte le motif ISO normalisé (avec la version du référentiel qui l'a nommé), l'explication
-- donnée au payeur, la suite (re-présentation ou paiement manuel) et, quand l'argent était déjà encaissé, la **contre-passation**
-- de l'encaissement (une écriture de sens contraire sur la même facture : l'encaissement d'origine ne change pas).
--
-- * `ent_fac_encaissement` accepte désormais une écriture **négative**, liée à l'encaissement qu'elle contre-passe (une seule
--   fois, même facture, montant exactement opposé). Toutes les sommes d'encaissements restent donc des sommes simples.
-- * `ent_pay_rtransaction` : le fait. `ent_pay_rtr_enquete` : l'enquête d'un *refund* (preuve de signature, conclusion).
-- * `ent_pay_quittance_annulation` : la pièce d'annulation d'une quittance (la quittance ne se modifie jamais).
-- * `ent_pay_relances_suspendues` : aucune relance automatique pendant 10 jours après un *refund*.
-- * Le lot remis dont plus aucun prélèvement n'est en cours (tous rejetés ou révoqués) peut s'annuler (corps de 5506 repris).

-- ── Contre-passation d'un encaissement ──────────────────────────────────────────────────────────────────────────
ALTER TABLE public.ent_fac_encaissement ADD COLUMN IF NOT EXISTS contrepasse_encaissement_id UUID REFERENCES public.ent_fac_encaissement (id);
ALTER TABLE public.ent_fac_encaissement DROP CONSTRAINT IF EXISTS ent_fac_encaissement_montant_chk;
ALTER TABLE public.ent_fac_encaissement ADD CONSTRAINT ent_fac_encaissement_montant_chk CHECK (
    -- Deux colonnes désignent l'encaissement contre-passé : `contre_passe_id` (P1d, annulation d'un règlement, migration 5503)
    -- et `contrepasse_encaissement_id` (P4, R-transactions). La règle les accepte l'une comme l'autre : sans cela, la
    -- contre-passation de P1d violait cette contrainte (19-12, tranche 18 de la file).
    (montant_centimes > 0 AND contrepasse_encaissement_id IS NULL AND contre_passe_id IS NULL)
    OR (montant_centimes < 0 AND (contrepasse_encaissement_id IS NOT NULL OR contre_passe_id IS NOT NULL)));
CREATE UNIQUE INDEX IF NOT EXISTS ent_fac_encaissement_contrepasse_uq
    ON public.ent_fac_encaissement (contrepasse_encaissement_id) WHERE contrepasse_encaissement_id IS NOT NULL;

CREATE OR REPLACE FUNCTION public.ent_fac_encaissement_contrepasse_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE v_montant BIGINT; v_facture UUID; v_etab UUID;
BEGIN
    IF NEW.contrepasse_encaissement_id IS NULL THEN
        RETURN NEW;
    END IF;
    SELECT montant_centimes, facture_id, etablissement_id INTO v_montant, v_facture, v_etab
      FROM public.ent_fac_encaissement WHERE id = NEW.contrepasse_encaissement_id;
    IF NOT FOUND OR v_etab <> NEW.etablissement_id OR v_montant <= 0 OR v_facture <> NEW.facture_id OR NEW.montant_centimes <> -v_montant THEN
        RAISE EXCEPTION 'ent_fac_encaissement : une contre-passation reprend exactement un encaissement positif de la même facture'
            USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_fac_encaissement_contrepasse_garde_trg ON public.ent_fac_encaissement;
CREATE TRIGGER ent_fac_encaissement_contrepasse_garde_trg BEFORE INSERT ON public.ent_fac_encaissement
    FOR EACH ROW EXECUTE FUNCTION public.ent_fac_encaissement_contrepasse_garde();

-- ── R-transactions ──────────────────────────────────────────────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_pay_rtransaction (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    numero BIGINT NOT NULL CHECK (numero >= 1),
    type TEXT NOT NULL CHECK (type IN ('reject', 'return', 'refund', 'reversal', 'revocation')),
    prelevement_id UUID NOT NULL REFERENCES public.ent_fac_sepa_prelevement (id),
    lot_id UUID,
    foyer_id UUID NOT NULL,
    facture_id UUID NOT NULL,
    echeance_id UUID,
    mandat_id UUID NOT NULL,
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0),
    -- Date de règlement interbancaire du prélèvement (sa date d'exécution) et date de l'avis de la banque (ou du geste).
    date_reglement DATE NOT NULL,
    recue_le DATE NOT NULL,
    -- Jours ouvrés TARGET entre le règlement et l'avis (return, reversal) ; fenêtre du remboursement (refund).
    delai_ouvres INTEGER CHECK (delai_ouvres IS NULL OR delai_ouvres >= 0),
    fenetre TEXT CHECK (fenetre IS NULL OR fenetre IN ('8_semaines', '13_mois')),
    -- Motif ISO 20022 normalisé, nommé par un référentiel versionné (`referentiel_version`).
    code_motif TEXT NOT NULL CHECK (code_motif ~ '^[A-Z0-9]{2,8}$'),
    libelle_motif TEXT NOT NULL CHECK (length(libelle_motif) BETWEEN 1 AND 160),
    referentiel_version TEXT NOT NULL CHECK (length(referentiel_version) BETWEEN 1 AND 40),
    definitif BOOLEAN NOT NULL DEFAULT false,
    -- Motif imputable à l'établissement : jamais de frais, jamais compté contre la famille.
    cause_etablissement BOOLEAN NOT NULL DEFAULT false,
    motif_saisie TEXT CHECK (motif_saisie IS NULL OR length(motif_saisie) BETWEEN 1 AND 300),
    frais_centimes BIGINT NOT NULL DEFAULT 0 CHECK (frais_centimes >= 0),
    facture_frais_id UUID,
    -- Suite : l'échéance reprend (nouvelle annonce), le foyer repasse au paiement manuel, ou l'échéance est seulement rouverte.
    suite TEXT NOT NULL CHECK (suite IN ('representation', 'paiement_manuel', 'echeance_rouverte')),
    raison_manuel TEXT CHECK (raison_manuel IS NULL OR length(raison_manuel) <= 300),
    mandat_suspendu BOOLEAN NOT NULL DEFAULT false,
    encaissement_id UUID,
    contrepassation_id UUID,
    rejet_id UUID,
    lettrage_defait TEXT,
    pause_relances_jusqu DATE,
    -- Texte donné au payeur : pourquoi, et ce qui se passe maintenant.
    explication TEXT NOT NULL CHECK (length(explication) BETWEEN 1 AND 1000),
    saisi_par UUID NOT NULL,
    saisi_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_pay_rtransaction_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_pay_rtransaction_numero_uq UNIQUE (etablissement_id, numero),
    CONSTRAINT ent_pay_rtransaction_prelevement_uq UNIQUE (etablissement_id, prelevement_id),
    CONSTRAINT ent_pay_rtransaction_frais_chk CHECK (NOT cause_etablissement OR frais_centimes = 0),
    CONSTRAINT ent_pay_rtransaction_motif_chk CHECK (type NOT IN ('reversal', 'revocation') OR motif_saisie IS NOT NULL),
    CONSTRAINT ent_pay_rtransaction_refund_chk CHECK ((type = 'refund') = (fenetre IS NOT NULL)),
    CONSTRAINT ent_pay_rtransaction_refund_mandat_chk CHECK (type <> 'refund' OR pause_relances_jusqu IS NOT NULL),
    CONSTRAINT ent_pay_rtransaction_reversal_cause_chk CHECK (type NOT IN ('reversal', 'revocation') OR cause_etablissement),
    CONSTRAINT ent_pay_rtransaction_contrepassation_chk CHECK (contrepassation_id IS NULL OR type IN ('return', 'refund', 'reversal')),
    CONSTRAINT ent_pay_rtransaction_manuel_chk CHECK (suite <> 'paiement_manuel' OR raison_manuel IS NOT NULL)
);
CREATE INDEX IF NOT EXISTS ent_pay_rtransaction_foyer_idx ON public.ent_pay_rtransaction (etablissement_id, foyer_id, saisi_le DESC);
CREATE INDEX IF NOT EXISTS ent_pay_rtransaction_lot_idx ON public.ent_pay_rtransaction (etablissement_id, lot_id) WHERE lot_id IS NOT NULL;

-- Enquête d'un remboursement (refund) : preuve de la signature du mandat, puis conclusion. Une par R-transaction.
CREATE TABLE IF NOT EXISTS public.ent_pay_rtr_enquete (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    rtransaction_id UUID NOT NULL,
    mandat_id UUID NOT NULL,
    statut TEXT NOT NULL DEFAULT 'ouverte' CHECK (statut IN ('ouverte', 'preuve_jointe', 'close_fondee', 'close_non_fondee')),
    ouverte_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- Instantané de la preuve de signature du mandat (P2) au moment où l'enquête la joint.
    preuve_mode TEXT CHECK (preuve_mode IS NULL OR preuve_mode IN ('passkey', 'papier')),
    preuve_signe_le TIMESTAMPTZ,
    preuve_texte_sha256 TEXT CHECK (preuve_texte_sha256 IS NULL OR preuve_texte_sha256 ~ '^[0-9a-f]{64}$'),
    preuve_canal TEXT CHECK (preuve_canal IS NULL OR length(preuve_canal) <= 40),
    preuve_jointe_par UUID,
    preuve_jointe_le TIMESTAMPTZ,
    conclusion TEXT CHECK (conclusion IS NULL OR length(conclusion) BETWEEN 1 AND 500),
    close_par UUID,
    close_le TIMESTAMPTZ,
    CONSTRAINT ent_pay_rtr_enquete_rtr_fk FOREIGN KEY (etablissement_id, rtransaction_id) REFERENCES public.ent_pay_rtransaction (etablissement_id, id),
    CONSTRAINT ent_pay_rtr_enquete_uq UNIQUE (etablissement_id, rtransaction_id),
    CONSTRAINT ent_pay_rtr_enquete_close_chk CHECK ((statut IN ('close_fondee', 'close_non_fondee')) = (close_le IS NOT NULL AND close_par IS NOT NULL AND conclusion IS NOT NULL)),
    -- On ne conclut « non fondée » (mandat maintenu) que sur une preuve de signature jointe : sans preuve, la famille a raison.
    CONSTRAINT ent_pay_rtr_enquete_preuve_chk CHECK (statut NOT IN ('preuve_jointe', 'close_non_fondee') OR preuve_signe_le IS NOT NULL)
);

-- Pièce d'annulation d'une quittance (la quittance, figée, ne change pas).
CREATE TABLE IF NOT EXISTS public.ent_pay_quittance_annulation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    quittance_id UUID NOT NULL REFERENCES public.ent_fac_quittance (id),
    rtransaction_id UUID NOT NULL,
    numero TEXT NOT NULL CHECK (length(numero) BETWEEN 1 AND 40),
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_pay_quittance_annulation_rtr_fk FOREIGN KEY (etablissement_id, rtransaction_id) REFERENCES public.ent_pay_rtransaction (etablissement_id, id),
    CONSTRAINT ent_pay_quittance_annulation_uq UNIQUE (etablissement_id, quittance_id),
    CONSTRAINT ent_pay_quittance_annulation_numero_uq UNIQUE (etablissement_id, numero)
);

-- ── Gardes ──────────────────────────────────────────────────────────────────────────────────────────────────────
-- Faits : ajout seul.
CREATE OR REPLACE FUNCTION public.ent_pay_rtr_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION '% : ajout seul (une R-transaction ne se modifie ni ne se supprime ; une erreur se corrige par une pièce de sens contraire)', TG_TABLE_NAME
        USING ERRCODE = '23514';
END;
$$;
DROP TRIGGER IF EXISTS ent_pay_rtransaction_ajout_seul_trg ON public.ent_pay_rtransaction;
CREATE TRIGGER ent_pay_rtransaction_ajout_seul_trg BEFORE UPDATE OR DELETE ON public.ent_pay_rtransaction
    FOR EACH ROW EXECUTE FUNCTION public.ent_pay_rtr_ajout_seul();
DROP TRIGGER IF EXISTS ent_pay_quittance_annulation_ajout_seul_trg ON public.ent_pay_quittance_annulation;
CREATE TRIGGER ent_pay_quittance_annulation_ajout_seul_trg BEFORE UPDATE OR DELETE ON public.ent_pay_quittance_annulation
    FOR EACH ROW EXECUTE FUNCTION public.ent_pay_rtr_ajout_seul();

-- Enquête : l'ordre des étapes ne se renverse pas, la preuve jointe ne se remplace pas, la conclusion est définitive.
CREATE OR REPLACE FUNCTION public.ent_pay_rtr_enquete_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_pay_rtr_enquete : suppression interdite' USING ERRCODE = '23514';
    END IF;
    IF NEW.rtransaction_id <> OLD.rtransaction_id OR NEW.mandat_id <> OLD.mandat_id OR NEW.ouverte_le <> OLD.ouverte_le THEN
        RAISE EXCEPTION 'ent_pay_rtr_enquete : seules la preuve et la conclusion évoluent' USING ERRCODE = '23514';
    END IF;
    IF OLD.statut IN ('close_fondee', 'close_non_fondee') THEN
        RAISE EXCEPTION 'ent_pay_rtr_enquete : une enquête close ne change plus' USING ERRCODE = '23514';
    END IF;
    IF OLD.preuve_jointe_le IS NOT NULL AND (NEW.preuve_signe_le IS DISTINCT FROM OLD.preuve_signe_le
       OR NEW.preuve_texte_sha256 IS DISTINCT FROM OLD.preuve_texte_sha256 OR NEW.preuve_jointe_le IS DISTINCT FROM OLD.preuve_jointe_le) THEN
        RAISE EXCEPTION 'ent_pay_rtr_enquete : la preuve jointe ne se remplace pas' USING ERRCODE = '23514';
    END IF;
    IF NEW.statut <> OLD.statut AND NOT (
           (OLD.statut = 'ouverte' AND NEW.statut IN ('preuve_jointe', 'close_fondee'))
        OR (OLD.statut = 'preuve_jointe' AND NEW.statut IN ('close_fondee', 'close_non_fondee'))) THEN
        RAISE EXCEPTION 'ent_pay_rtr_enquete : passage de % à % refusé', OLD.statut, NEW.statut USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_pay_rtr_enquete_garde_trg ON public.ent_pay_rtr_enquete;
CREATE TRIGGER ent_pay_rtr_enquete_garde_trg BEFORE UPDATE OR DELETE ON public.ent_pay_rtr_enquete
    FOR EACH ROW EXECUTE FUNCTION public.ent_pay_rtr_enquete_garde();

-- ── Relances suspendues après un remboursement ──────────────────────────────────────────────────────────────────
CREATE OR REPLACE FUNCTION public.ent_pay_relances_suspendues(p_etab UUID, p_foyer UUID, p_jour DATE) RETURNS boolean
LANGUAGE sql STABLE
SET search_path = pg_catalog, public, pg_temp
AS $$
    SELECT EXISTS (SELECT 1 FROM public.ent_pay_rtransaction r
                    WHERE r.etablissement_id = p_etab AND r.foyer_id = p_foyer AND r.type = 'refund'
                      AND r.pause_relances_jusqu IS NOT NULL AND r.pause_relances_jusqu >= p_jour);
$$;

-- ── Lot : un lot remis dont tous les prélèvements sont rejetés ou révoqués s'annule (corps de 5506 repris) ──────
CREATE OR REPLACE FUNCTION public.ent_pay_lot_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_pay_lot : suppression interdite' USING ERRCODE = '23514';
    END IF;
    IF NEW.numero <> OLD.numero OR NEW.serie <> OLD.serie OR NEW.creancier_id <> OLD.creancier_id OR NEW.mois <> OLD.mois
       OR NEW.total_centimes <> OLD.total_centimes OR NEW.nb_lignes <> OLD.nb_lignes OR NEW.nb_ecartes <> OLD.nb_ecartes
       OR NEW.seuil_seconde_validation_centimes <> OLD.seuil_seconde_validation_centimes OR NEW.cree_par <> OLD.cree_par THEN
        RAISE EXCEPTION 'ent_pay_lot : un lot ne se modifie pas (il s''annule et se refait)' USING ERRCODE = '23514';
    END IF;
    IF OLD.statut IN ('annule', 'execute') AND NEW.statut <> OLD.statut THEN
        RAISE EXCEPTION 'ent_pay_lot : un lot % ne change plus d''état', OLD.statut USING ERRCODE = '23514';
    END IF;
    IF NEW.statut <> OLD.statut AND NOT (
           (OLD.statut = 'prepare' AND NEW.statut IN ('attente_seconde_validation', 'valide', 'annule'))
        OR (OLD.statut = 'attente_seconde_validation' AND NEW.statut IN ('valide', 'annule'))
        OR (OLD.statut = 'valide' AND NEW.statut IN ('remis', 'annule'))
        OR (OLD.statut = 'remis' AND NEW.statut IN ('execute', 'annule'))) THEN
        RAISE EXCEPTION 'ent_pay_lot : passage de % à % refusé', OLD.statut, NEW.statut USING ERRCODE = '23514';
    END IF;
    -- Un lot remis ne s'annule que lorsque plus aucun de ses prélèvements n'est en cours ni exécuté (R-transactions).
    IF OLD.statut = 'remis' AND NEW.statut = 'annule' AND EXISTS (
        SELECT 1 FROM public.ent_fac_sepa_prelevement p
         WHERE p.etablissement_id = OLD.etablissement_id AND p.lot_id = OLD.id AND p.statut IN ('prevu', 'exporte', 'execute')) THEN
        RAISE EXCEPTION 'ent_pay_lot : un lot remis ne s''annule que si tous ses prélèvements sont rejetés ou révoqués' USING ERRCODE = '23514';
    END IF;
    IF OLD.valide_1_par IS NOT NULL AND NEW.valide_1_par IS DISTINCT FROM OLD.valide_1_par THEN
        RAISE EXCEPTION 'ent_pay_lot : la première validation ne se modifie pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.valide_2_par IS NOT NULL AND NEW.valide_2_par IS DISTINCT FROM OLD.valide_2_par THEN
        RAISE EXCEPTION 'ent_pay_lot : la seconde validation ne se modifie pas' USING ERRCODE = '23514';
    END IF;
    IF NEW.statut IN ('valide', 'remis', 'execute') AND OLD.statut = 'prepare' AND NEW.total_centimes > NEW.seuil_seconde_validation_centimes THEN
        RAISE EXCEPTION 'ent_pay_lot : seconde validation obligatoire au-delà du seuil' USING ERRCODE = '23514';
    END IF;
    IF NEW.statut = 'valide' AND OLD.statut = 'attente_seconde_validation' AND NEW.valide_2_par IS NULL THEN
        RAISE EXCEPTION 'ent_pay_lot : seconde validation absente' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;

SELECT public.ent_rls_poser(ARRAY['ent_pay_rtransaction', 'ent_pay_rtr_enquete', 'ent_pay_quittance_annulation']);
