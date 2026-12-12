-- 5504 — Socle 25 (paiements), lot P2 « mandats électroniques » (`25_PAIEMENTS.md` §7.2, §15.2 ; PAY-111 à PAY-126 ;
-- PAY-221, PAY-225, PAY-226 ; CF-41 à CF-44, CF-52).
--
-- Le mandat historique (`ent_fac_sepa_mandat`) est **enrichi** (pas de second mandat) : payeur propre, états du cycle de
-- vie, version, indicateur de signataire, entité de facturation (PAY-226). Les versions successives d'un mandat
-- (avenants : même RUM) vivent dans `ent_fin_mandat_version` (ajout seul, IBAN chiffré) ; la preuve de signature dans
-- `ent_fin_mandat_preuve` (ajout seul) ; le défi de signature dans `ent_fin_mandat_defi` (éphémère, à usage unique).
-- Aucun JSON, aucun CASCADE, RLS. Les mandats existants gardent `origine = 'historique'` : preuve non conservée, à
-- re-signer en ligne (invitation, pas de révocation automatique).

-- ── Mandat enrichi ──────────────────────────────────────────────────────────────────────────────────────────────
ALTER TABLE public.ent_fac_sepa_mandat DROP CONSTRAINT IF EXISTS ent_fac_sepa_mandat_statut_chk;
ALTER TABLE public.ent_fac_sepa_mandat ADD CONSTRAINT ent_fac_sepa_mandat_statut_chk CHECK (
    statut IN ('actif', 'revoke', 'en_attente_signature', 'en_attente_controle', 'suspendu', 'caduc', 'remplace'));
ALTER TABLE public.ent_fac_sepa_mandat
    ADD COLUMN IF NOT EXISTS payeur_user_id UUID,
    ADD COLUMN IF NOT EXISTS payeur_majeur BOOLEAN NOT NULL DEFAULT false,
    ADD COLUMN IF NOT EXISTS signataire_user_id UUID,
    ADD COLUMN IF NOT EXISTS entite_facturation_id UUID,
    ADD COLUMN IF NOT EXISTS type_mandat TEXT NOT NULL DEFAULT 'rcur',
    ADD COLUMN IF NOT EXISTS origine TEXT NOT NULL DEFAULT 'historique',
    ADD COLUMN IF NOT EXISTS version INTEGER NOT NULL DEFAULT 1,
    ADD COLUMN IF NOT EXISTS preuve_id UUID,
    ADD COLUMN IF NOT EXISTS scan_document_id UUID,
    ADD COLUMN IF NOT EXISTS controle_par UUID,
    ADD COLUMN IF NOT EXISTS saisi_par UUID,
    ADD COLUMN IF NOT EXISTS motif_etat TEXT,
    ADD COLUMN IF NOT EXISTS etat_le TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS derniere_collecte_le DATE,
    ADD COLUMN IF NOT EXISTS caduc_avis_le DATE,
    ADD COLUMN IF NOT EXISTS invitation_resigner_le DATE;
ALTER TABLE public.ent_fac_sepa_mandat DROP CONSTRAINT IF EXISTS ent_fac_sepa_mandat_type_chk;
ALTER TABLE public.ent_fac_sepa_mandat ADD CONSTRAINT ent_fac_sepa_mandat_type_chk CHECK (type_mandat IN ('rcur', 'ooff'));
ALTER TABLE public.ent_fac_sepa_mandat DROP CONSTRAINT IF EXISTS ent_fac_sepa_mandat_origine_chk;
ALTER TABLE public.ent_fac_sepa_mandat ADD CONSTRAINT ent_fac_sepa_mandat_origine_chk CHECK (
    origine IN ('historique', 'electronique', 'papier'));
ALTER TABLE public.ent_fac_sepa_mandat DROP CONSTRAINT IF EXISTS ent_fac_sepa_mandat_motif_chk;
ALTER TABLE public.ent_fac_sepa_mandat ADD CONSTRAINT ent_fac_sepa_mandat_motif_chk CHECK (
    motif_etat IS NULL OR length(motif_etat) <= 300);
-- Le contrôle d'un mandat papier est fait par une autre personne que celle qui l'a saisi (S-171).
ALTER TABLE public.ent_fac_sepa_mandat DROP CONSTRAINT IF EXISTS ent_fac_sepa_mandat_controle_chk;
ALTER TABLE public.ent_fac_sepa_mandat ADD CONSTRAINT ent_fac_sepa_mandat_controle_chk CHECK (
    controle_par IS NULL OR saisi_par IS NULL OR controle_par <> saisi_par);
-- Un mandat papier ne devient jamais actif sans scan (le scan est une pièce du coffre, socle 7).
ALTER TABLE public.ent_fac_sepa_mandat DROP CONSTRAINT IF EXISTS ent_fac_sepa_mandat_papier_scan_chk;
ALTER TABLE public.ent_fac_sepa_mandat ADD CONSTRAINT ent_fac_sepa_mandat_papier_scan_chk CHECK (
    origine <> 'papier' OR scan_document_id IS NOT NULL);

-- Empreinte HMAC de l'IBAN (jamais l'IBAN) : détecte le même compte sur deux mandats sans le déchiffrer.
ALTER TABLE public.ent_fac_sepa_mandat ADD COLUMN IF NOT EXISTS iban_empreinte TEXT;

CREATE UNIQUE INDEX IF NOT EXISTS ent_fac_sepa_mandat_etab_id_uq ON public.ent_fac_sepa_mandat (etablissement_id, id);

-- Un mandat actif par payeur et par foyer (et un seul mandat « historique » sans payeur par foyer, comme avant).
DROP INDEX IF EXISTS public.ent_fac_sepa_mandat_actif_foyer_uq;
CREATE UNIQUE INDEX IF NOT EXISTS ent_fac_sepa_mandat_actif_payeur_uq
    ON public.ent_fac_sepa_mandat (etablissement_id, foyer_id, COALESCE(payeur_user_id, '00000000-0000-0000-0000-000000000000'::uuid))
    WHERE statut = 'actif';
-- Un seul mandat en cours de signature ou de contrôle par payeur et par foyer.
CREATE UNIQUE INDEX IF NOT EXISTS ent_fac_sepa_mandat_attente_payeur_uq
    ON public.ent_fac_sepa_mandat (etablissement_id, foyer_id, COALESCE(payeur_user_id, '00000000-0000-0000-0000-000000000000'::uuid))
    WHERE statut IN ('en_attente_signature', 'en_attente_controle');
CREATE INDEX IF NOT EXISTS ent_fac_sepa_mandat_payeur_idx
    ON public.ent_fac_sepa_mandat (etablissement_id, payeur_user_id) WHERE payeur_user_id IS NOT NULL;

-- Double contrôle d'un mandat papier (S-171) : activé par défaut.
ALTER TABLE public.ent_fin_parametres ADD COLUMN IF NOT EXISTS mandat_papier_double_controle BOOLEAN NOT NULL DEFAULT true;

-- ── Versions (avenants) : ajout seul, IBAN chiffré ──────────────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_fin_mandat_version (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    mandat_id UUID NOT NULL,
    numero INTEGER NOT NULL CHECK (numero >= 1),
    iban TEXT NOT NULL,
    bic TEXT,
    titulaire TEXT NOT NULL,
    iban_empreinte TEXT NOT NULL,
    -- Compte joint, grand-parent : le titulaire (s'il a un compte) est le signataire.
    signataire_user_id UUID NOT NULL,
    etat TEXT NOT NULL DEFAULT 'en_attente' CHECK (etat IN ('en_attente', 'signee', 'abandonnee')),
    preuve_id UUID,
    -- Vrai tant que le fichier suivant n'a pas porté l'indicateur d'amendement (`AmdmntInd`, lot P3b).
    amendement_a_transmettre BOOLEAN NOT NULL DEFAULT false,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    signee_le TIMESTAMPTZ,
    CONSTRAINT ent_fin_mandat_version_mandat_fk FOREIGN KEY (etablissement_id, mandat_id)
        REFERENCES public.ent_fac_sepa_mandat (etablissement_id, id),
    CONSTRAINT ent_fin_mandat_version_uq UNIQUE (etablissement_id, mandat_id, numero)
);
-- Une seule version en attente de signature par mandat.
CREATE UNIQUE INDEX IF NOT EXISTS ent_fin_mandat_version_attente_uq
    ON public.ent_fin_mandat_version (etablissement_id, mandat_id) WHERE etat = 'en_attente';

-- ── Preuve de signature : ajout seul ────────────────────────────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_fin_mandat_preuve (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    mandat_id UUID NOT NULL,
    version_numero INTEGER NOT NULL CHECK (version_numero >= 1),
    mode TEXT NOT NULL CHECK (mode IN ('passkey', 'papier')),
    signataire_user_id UUID NOT NULL,
    texte_version TEXT NOT NULL CHECK (length(texte_version) BETWEEN 1 AND 40),
    -- Empreinte du texte exact présenté (RUM, titulaire, IBAN complet, créancier) : sans l'IBAN en clair en base.
    texte_sha256 TEXT NOT NULL CHECK (texte_sha256 ~ '^[0-9a-f]{64}$'),
    intention_sha256 TEXT CHECK (intention_sha256 IS NULL OR intention_sha256 ~ '^[0-9a-f]{64}$'),
    lien_sha256 TEXT CHECK (lien_sha256 IS NULL OR lien_sha256 ~ '^[0-9a-f]{64}$'),
    nonce TEXT,
    defi_webauthn TEXT,
    credential_id TEXT,
    client_data TEXT,
    authenticator_data TEXT,
    assertion_signature TEXT,
    canal TEXT NOT NULL CHECK (length(canal) <= 80),
    -- Créancier au moment de la signature (non secret) : le texte signé reste recalculable après un changement de créancier.
    creancier_nom TEXT NOT NULL CHECK (length(creancier_nom) <= 140),
    creancier_ics TEXT NOT NULL CHECK (length(creancier_ics) <= 35),
    signe_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_fin_mandat_preuve_mandat_fk FOREIGN KEY (etablissement_id, mandat_id)
        REFERENCES public.ent_fac_sepa_mandat (etablissement_id, id),
    CONSTRAINT ent_fin_mandat_preuve_passkey_chk CHECK (
        mode <> 'passkey' OR (lien_sha256 IS NOT NULL AND credential_id IS NOT NULL AND client_data IS NOT NULL
                              AND authenticator_data IS NOT NULL AND assertion_signature IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS ent_fin_mandat_preuve_mandat_idx ON public.ent_fin_mandat_preuve (etablissement_id, mandat_id);

-- ── Défi de signature (passkey) : usage unique, cinq minutes ────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_fin_mandat_defi (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    mandat_id UUID NOT NULL,
    version_numero INTEGER NOT NULL,
    signataire_user_id UUID NOT NULL,
    texte_version TEXT NOT NULL,
    texte_sha256 TEXT NOT NULL,
    intention_texte TEXT NOT NULL,
    intention_sha256 TEXT NOT NULL,
    nonce TEXT NOT NULL,
    defi_webauthn TEXT NOT NULL,
    etat_webauthn TEXT NOT NULL,
    lien_sha256 TEXT NOT NULL,
    expire_le TIMESTAMPTZ NOT NULL,
    consomme_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_fin_mandat_defi_mandat_fk FOREIGN KEY (etablissement_id, mandat_id)
        REFERENCES public.ent_fac_sepa_mandat (etablissement_id, id)
);

-- ── Gardes ──────────────────────────────────────────────────────────────────────────────────────────────────────
CREATE OR REPLACE FUNCTION public.ent_fin_mandat_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION '% : ajout seul (preuve de signature)', TG_TABLE_NAME USING ERRCODE = '23514';
END;
$$;
DROP TRIGGER IF EXISTS ent_fin_mandat_preuve_ajout_seul_trg ON public.ent_fin_mandat_preuve;
CREATE TRIGGER ent_fin_mandat_preuve_ajout_seul_trg BEFORE UPDATE OR DELETE ON public.ent_fin_mandat_preuve
    FOR EACH ROW EXECUTE FUNCTION public.ent_fin_mandat_ajout_seul();

-- Une version ne change que d'état (en attente → signée ou abandonnée) ; ses coordonnées bancaires ne se modifient jamais.
CREATE OR REPLACE FUNCTION public.ent_fin_mandat_version_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_fin_mandat_version : suppression interdite (historique des IBAN)' USING ERRCODE = '23514';
    END IF;
    IF NEW.iban IS DISTINCT FROM OLD.iban OR NEW.bic IS DISTINCT FROM OLD.bic OR NEW.titulaire IS DISTINCT FROM OLD.titulaire
       OR NEW.iban_empreinte IS DISTINCT FROM OLD.iban_empreinte OR NEW.numero <> OLD.numero
       OR NEW.mandat_id <> OLD.mandat_id OR NEW.signataire_user_id <> OLD.signataire_user_id THEN
        RAISE EXCEPTION 'ent_fin_mandat_version : les coordonnées d''une version ne se modifient pas (avenant = nouvelle version)'
            USING ERRCODE = '23514';
    END IF;
    IF OLD.etat <> 'en_attente' AND NEW.etat <> OLD.etat THEN
        RAISE EXCEPTION 'ent_fin_mandat_version : une version signée ou abandonnée ne change plus d''état' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_fin_mandat_version_garde_trg ON public.ent_fin_mandat_version;
CREATE TRIGGER ent_fin_mandat_version_garde_trg BEFORE UPDATE OR DELETE ON public.ent_fin_mandat_version
    FOR EACH ROW EXECUTE FUNCTION public.ent_fin_mandat_version_garde();

-- Cycle de vie du mandat : `actif` ne se crée qu'après une preuve ou un scan contrôlé ; un mandat révoqué, caduc ou
-- remplacé ne revient jamais à un état actif ; la RUM ne change jamais (avenant : même RUM).
CREATE OR REPLACE FUNCTION public.ent_fac_sepa_mandat_cycle_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.origine <> 'historique' AND NEW.statut = 'actif' THEN
            RAISE EXCEPTION 'ent_fac_sepa_mandat : un mandat électronique ou papier ne naît pas actif' USING ERRCODE = '23514';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.rum <> OLD.rum THEN
        RAISE EXCEPTION 'ent_fac_sepa_mandat : la RUM ne change jamais' USING ERRCODE = '23514';
    END IF;
    IF OLD.statut IN ('revoke', 'caduc', 'remplace') AND NEW.statut <> OLD.statut THEN
        RAISE EXCEPTION 'ent_fac_sepa_mandat : un mandat % ne revient pas à un autre état', OLD.statut USING ERRCODE = '23514';
    END IF;
    IF NEW.statut = 'actif' AND OLD.statut <> 'actif' AND NEW.origine <> 'historique'
       AND OLD.statut NOT IN ('en_attente_signature', 'en_attente_controle', 'suspendu') THEN
        RAISE EXCEPTION 'ent_fac_sepa_mandat : activation depuis % refusée', OLD.statut USING ERRCODE = '23514';
    END IF;
    IF NEW.statut = 'actif' AND OLD.statut IN ('en_attente_signature', 'en_attente_controle') AND NEW.origine <> 'historique'
       AND NEW.preuve_id IS NULL AND NEW.scan_document_id IS NULL THEN
        RAISE EXCEPTION 'ent_fac_sepa_mandat : activation sans preuve de signature ni scan' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_fac_sepa_mandat_cycle_garde_trg ON public.ent_fac_sepa_mandat;
CREATE TRIGGER ent_fac_sepa_mandat_cycle_garde_trg BEFORE INSERT OR UPDATE ON public.ent_fac_sepa_mandat
    FOR EACH ROW EXECUTE FUNCTION public.ent_fac_sepa_mandat_cycle_garde();

-- « Le mandat du payeur sortant ne sert plus » (§7.2) : un mandat rattaché à un payeur n'est utilisable que tant que cette
-- personne reste payeur du foyer (lien actif `est_payeur`) ou, pour un élève majeur, tant que le mandat est le sien.
-- Jamais de transfert du mandat d'une personne à une autre.
CREATE OR REPLACE FUNCTION public.ent_fin_mandat_utilisable(p_etab UUID, p_mandat UUID) RETURNS boolean
LANGUAGE sql STABLE
SET search_path = pg_catalog, public, pg_temp
AS $$
    SELECT EXISTS (
        SELECT 1 FROM public.ent_fac_sepa_mandat m
         WHERE m.etablissement_id = p_etab AND m.id = p_mandat AND m.statut = 'actif'
           AND (m.payeur_user_id IS NULL
                OR m.payeur_majeur
                OR EXISTS (SELECT 1 FROM public.ent_eleve_lien_actif l
                            WHERE l.etablissement_id = m.etablissement_id AND l.foyer_id = m.foyer_id
                              AND l.user_id = m.payeur_user_id AND l.est_payeur)));
$$;

-- R-P9 renforcé : aucun prélèvement sur un mandat inutilisable (statut ou payeur sorti) — corps de 520 repris, sans autre changement.
CREATE OR REPLACE FUNCTION public.ent_fac_sepa_prelevement_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NOT public.ent_fin_mandat_utilisable(NEW.etablissement_id, NEW.mandat_id) THEN
            RAISE EXCEPTION 'prélèvement refusé : le mandat % n''est pas utilisable (statut ou payeur)', NEW.mandat_id
                USING ERRCODE = 'restrict_violation';
        END IF;
        RETURN NEW;
    END IF;
    -- R-P6 : on n'exporte (prevu -> exporte) que ce qui a été pré-notifié.
    IF NEW.statut = 'exporte' AND OLD.statut <> 'exporte' AND NEW.prenotification_id IS NULL THEN
        RAISE EXCEPTION 'prélèvement % : export refusé sans pré-notification', OLD.id
            USING ERRCODE = 'restrict_violation';
    END IF;
    RETURN NEW;
END
$$;

SELECT public.ent_rls_poser(ARRAY['ent_fin_mandat_version', 'ent_fin_mandat_preuve', 'ent_fin_mandat_defi']);
