-- 5508 — Socle 25 (paiements), lots P5a « relevés bancaires » et P5b « rapprochement » (`25_PAIEMENTS.md` §9, §21 ;
-- PAY-175 à PAY-179 ; R-P12, R-P13, R-P23).
--
-- Un relevé importé est un **fait bancaire** : il ne se modifie ni ne se supprime (ajout seul). Le rapprochement est un lien
-- entre une ligne de relevé et un objet de ScolIA ; il s'annule (motif, trace) mais ne s'efface pas. L'IBAN du compte
-- porteur n'est jamais stocké : empreinte HMAC et masque seulement. Aucun JSON, aucun CASCADE, RLS.

-- ── Profils d'import CSV (PAY-108) ──────────────────────────────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_fin_releve_profil (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    nom TEXT NOT NULL CHECK (length(btrim(nom)) BETWEEN 1 AND 80),
    separateur TEXT NOT NULL CHECK (separateur IN (chr(59), ',', chr(9), '|')),
    entete BOOLEAN NOT NULL DEFAULT true,
    format_date TEXT NOT NULL CHECK (format_date IN ('jj/mm/aaaa', 'aaaa-mm-jj', 'jj/mm/aa')),
    decimal TEXT NOT NULL CHECK (decimal IN (',', '.')),
    col_date INTEGER NOT NULL CHECK (col_date BETWEEN 0 AND 60),
    col_valeur INTEGER CHECK (col_valeur BETWEEN 0 AND 60),
    col_libelle INTEGER NOT NULL CHECK (col_libelle BETWEEN 0 AND 60),
    col_montant INTEGER CHECK (col_montant BETWEEN 0 AND 60),
    col_debit INTEGER CHECK (col_debit BETWEEN 0 AND 60),
    col_credit INTEGER CHECK (col_credit BETWEEN 0 AND 60),
    col_reference INTEGER CHECK (col_reference BETWEEN 0 AND 60),
    col_e2e INTEGER CHECK (col_e2e BETWEEN 0 AND 60),
    col_contrepartie INTEGER CHECK (col_contrepartie BETWEEN 0 AND 60),
    actif BOOLEAN NOT NULL DEFAULT true,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_fin_releve_profil_sens_chk CHECK (
        (col_montant IS NOT NULL AND col_debit IS NULL AND col_credit IS NULL)
        OR (col_montant IS NULL AND col_debit IS NOT NULL AND col_credit IS NOT NULL)),
    CONSTRAINT ent_fin_releve_profil_sep_chk CHECK (separateur <> decimal),
    CONSTRAINT ent_fin_releve_profil_etab_id_uq UNIQUE (etablissement_id, id)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_fin_releve_profil_nom_uq
    ON public.ent_fin_releve_profil (etablissement_id, lower(btrim(nom))) WHERE actif;

-- ── Relevés : ajout seul ────────────────────────────────────────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_fin_releve (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    format TEXT NOT NULL CHECK (format IN ('camt053', 'camt054', 'csv')),
    numero TEXT CHECK (numero IS NULL OR length(numero) BETWEEN 1 AND 60),
    -- Compte porteur : empreinte HMAC (jamais l'IBAN) et masque d'affichage.
    compte_empreinte TEXT CHECK (compte_empreinte IS NULL OR compte_empreinte ~ '^[0-9a-f]{64}$'),
    compte_masque TEXT CHECK (compte_masque IS NULL OR length(compte_masque) <= 40),
    du DATE NOT NULL,
    au DATE NOT NULL,
    nb_lignes INTEGER NOT NULL CHECK (nb_lignes >= 1),
    total_credits_centimes BIGINT NOT NULL CHECK (total_credits_centimes >= 0),
    total_debits_centimes BIGINT NOT NULL CHECK (total_debits_centimes >= 0),
    solde_ouverture_centimes BIGINT,
    solde_cloture_centimes BIGINT,
    -- Empreinte du contenu canonique : un relevé réimporté (même contenu, autre mise en forme) est reconnu.
    empreinte TEXT NOT NULL CHECK (empreinte ~ '^[0-9a-f]{64}$'),
    -- Fichier source, conservé comme objet (registre `ent_objet`) ; plusieurs relevés d'un même fichier le partagent.
    fichier_cle TEXT NOT NULL CHECK (length(fichier_cle) BETWEEN 1 AND 300),
    fichier_sha256 TEXT NOT NULL CHECK (fichier_sha256 ~ '^[0-9a-f]{64}$'),
    profil_id UUID,
    importe_par UUID NOT NULL,
    importe_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_fin_releve_periode_chk CHECK (du <= au),
    CONSTRAINT ent_fin_releve_empreinte_uq UNIQUE (etablissement_id, empreinte),
    CONSTRAINT ent_fin_releve_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_fin_releve_profil_fk FOREIGN KEY (etablissement_id, profil_id)
        REFERENCES public.ent_fin_releve_profil (etablissement_id, id)
);
-- Même compte, même numéro, même date de fin : un seul relevé (un contenu différent est un conflit à arbitrer par un humain).
CREATE UNIQUE INDEX IF NOT EXISTS ent_fin_releve_numero_uq
    ON public.ent_fin_releve (etablissement_id, compte_empreinte, numero, au, format)
    WHERE compte_empreinte IS NOT NULL AND numero IS NOT NULL;
CREATE INDEX IF NOT EXISTS ent_fin_releve_au_idx ON public.ent_fin_releve (etablissement_id, au DESC);
CREATE INDEX IF NOT EXISTS ent_fin_releve_fichier_idx ON public.ent_fin_releve (etablissement_id, fichier_sha256);

CREATE TABLE IF NOT EXISTS public.ent_fin_releve_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    releve_id UUID NOT NULL,
    rang INTEGER NOT NULL CHECK (rang >= 1),
    date_operation DATE NOT NULL,
    date_valeur DATE,
    -- Centimes signés : crédit > 0, débit < 0.
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes <> 0 AND abs(montant_centimes) <= 100000000000),
    libelle TEXT NOT NULL CHECK (length(libelle) <= 500),
    reference TEXT CHECK (reference IS NULL OR length(reference) <= 140),
    end_to_end_id TEXT CHECK (end_to_end_id IS NULL OR length(end_to_end_id) BETWEEN 1 AND 35),
    contrepartie_nom TEXT CHECK (contrepartie_nom IS NULL OR length(contrepartie_nom) <= 140),
    code_banque TEXT CHECK (code_banque IS NULL OR length(code_banque) <= 40),
    retour BOOLEAN NOT NULL DEFAULT false,
    motif_retour TEXT CHECK (motif_retour IS NULL OR length(motif_retour) <= 35),
    CONSTRAINT ent_fin_releve_ligne_rang_uq UNIQUE (etablissement_id, releve_id, rang),
    CONSTRAINT ent_fin_releve_ligne_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_fin_releve_ligne_releve_fk FOREIGN KEY (etablissement_id, releve_id)
        REFERENCES public.ent_fin_releve (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_fin_releve_ligne_e2e_idx
    ON public.ent_fin_releve_ligne (etablissement_id, end_to_end_id) WHERE end_to_end_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS ent_fin_releve_ligne_date_idx
    ON public.ent_fin_releve_ligne (etablissement_id, date_operation, montant_centimes);

-- ── Rapprochements ──────────────────────────────────────────────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_fin_rapprochement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    ligne_id UUID NOT NULL,
    objet_type TEXT NOT NULL CHECK (objet_type IN ('prelevement', 'reglement', 'frais_bancaires', 'autre')),
    objet_id UUID,
    foyer_id UUID,
    mode TEXT NOT NULL CHECK (mode IN ('auto', 'manuel')),
    -- Règle qui a rendu le lien certain (`e2e`, `reference_facture`, `montant_date`, `frais`) ou `manuel`.
    regle TEXT NOT NULL CHECK (length(regle) BETWEEN 1 AND 40),
    -- Écriture comptable du 48 produite pour des frais bancaires (port `comptabiliser`), si elle a pu l'être.
    ecriture_id UUID,
    motif TEXT CHECK (motif IS NULL OR length(motif) <= 300),
    par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    annule_le TIMESTAMPTZ,
    annule_par UUID,
    annule_motif TEXT CHECK (annule_motif IS NULL OR length(annule_motif) <= 300),
    CONSTRAINT ent_fin_rapprochement_ligne_fk FOREIGN KEY (etablissement_id, ligne_id)
        REFERENCES public.ent_fin_releve_ligne (etablissement_id, id),
    CONSTRAINT ent_fin_rapprochement_objet_chk CHECK (
        (objet_type IN ('prelevement', 'reglement') AND objet_id IS NOT NULL) OR objet_type IN ('frais_bancaires', 'autre')),
    CONSTRAINT ent_fin_rapprochement_manuel_motif_chk CHECK (
        objet_type <> 'autre' OR (motif IS NOT NULL AND length(btrim(motif)) >= 3)),
    CONSTRAINT ent_fin_rapprochement_annul_chk CHECK (
        (annule_le IS NULL AND annule_par IS NULL AND annule_motif IS NULL)
        OR (annule_le IS NOT NULL AND annule_par IS NOT NULL AND annule_motif IS NOT NULL AND length(btrim(annule_motif)) >= 3))
);
-- Une ligne n'a qu'un rapprochement vivant ; un règlement n'est adossé qu'à une seule ligne vivante.
CREATE UNIQUE INDEX IF NOT EXISTS ent_fin_rapprochement_ligne_vivant_uq
    ON public.ent_fin_rapprochement (etablissement_id, ligne_id) WHERE annule_le IS NULL;
CREATE UNIQUE INDEX IF NOT EXISTS ent_fin_rapprochement_reglement_vivant_uq
    ON public.ent_fin_rapprochement (etablissement_id, objet_id) WHERE annule_le IS NULL AND objet_type = 'reglement';
CREATE INDEX IF NOT EXISTS ent_fin_rapprochement_objet_idx
    ON public.ent_fin_rapprochement (etablissement_id, objet_type, objet_id);

-- ── Gardes : ajout seul ─────────────────────────────────────────────────────────────────────────────────────────
CREATE OR REPLACE FUNCTION public.ent_fin_releve_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION '% : ajout seul (un relevé bancaire ne se modifie ni ne se supprime)', TG_TABLE_NAME USING ERRCODE = '23514';
END;
$$;
DROP TRIGGER IF EXISTS ent_fin_releve_ajout_seul_trg ON public.ent_fin_releve;
CREATE TRIGGER ent_fin_releve_ajout_seul_trg BEFORE UPDATE OR DELETE ON public.ent_fin_releve
    FOR EACH ROW EXECUTE FUNCTION public.ent_fin_releve_ajout_seul();
DROP TRIGGER IF EXISTS ent_fin_releve_ligne_ajout_seul_trg ON public.ent_fin_releve_ligne;
CREATE TRIGGER ent_fin_releve_ligne_ajout_seul_trg BEFORE UPDATE OR DELETE ON public.ent_fin_releve_ligne
    FOR EACH ROW EXECUTE FUNCTION public.ent_fin_releve_ajout_seul();

-- Un rapprochement ne change qu'une fois, par son annulation motivée ; il ne se supprime jamais.
CREATE OR REPLACE FUNCTION public.ent_fin_rapprochement_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_fin_rapprochement : suppression interdite (annuler avec un motif)' USING ERRCODE = '23514';
    END IF;
    IF OLD.annule_le IS NOT NULL THEN
        RAISE EXCEPTION 'ent_fin_rapprochement : un rapprochement annulé ne change plus' USING ERRCODE = '23514';
    END IF;
    IF NEW.ligne_id <> OLD.ligne_id OR NEW.objet_type <> OLD.objet_type OR NEW.objet_id IS DISTINCT FROM OLD.objet_id
       OR NEW.mode <> OLD.mode OR NEW.regle <> OLD.regle OR NEW.par <> OLD.par
       OR NEW.foyer_id IS DISTINCT FROM OLD.foyer_id OR NEW.motif IS DISTINCT FROM OLD.motif THEN
        RAISE EXCEPTION 'ent_fin_rapprochement : seule l''annulation motivée est permise' USING ERRCODE = '23514';
    END IF;
    -- L'écriture comptable des frais bancaires peut être produite après coup (une seule fois) ; elle ne change plus ensuite.
    IF NEW.ecriture_id IS DISTINCT FROM OLD.ecriture_id AND OLD.ecriture_id IS NOT NULL THEN
        RAISE EXCEPTION 'ent_fin_rapprochement : l''écriture comptable ne change plus' USING ERRCODE = '23514';
    END IF;
    IF NEW.annule_le IS NULL AND NEW.ecriture_id IS NOT DISTINCT FROM OLD.ecriture_id THEN
        RAISE EXCEPTION 'ent_fin_rapprochement : seule l''annulation motivée est permise' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_fin_rapprochement_garde_trg ON public.ent_fin_rapprochement;
CREATE TRIGGER ent_fin_rapprochement_garde_trg BEFORE UPDATE OR DELETE ON public.ent_fin_rapprochement
    FOR EACH ROW EXECUTE FUNCTION public.ent_fin_rapprochement_garde();

SELECT public.ent_rls_poser(ARRAY['ent_fin_releve_profil', 'ent_fin_releve', 'ent_fin_releve_ligne', 'ent_fin_rapprochement']);
