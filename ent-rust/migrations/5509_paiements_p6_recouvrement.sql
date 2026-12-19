-- 5509 — Socle 25 (paiements), lots P6a « parcours de relance gradué et situations » et P6b « plans d'apurement signés »
-- (`25_PAIEMENTS.md` §10 ; CF-65 à CF-68 ; R-P14, R-F20 ; CPCE L. 111-8). Plage 5500–5599 : 5509 est réservé à P6.
--
-- * Un **dossier de recouvrement** par foyer en retard (un seul ouvert à la fois) ; ses **relances** sont des *propositions*
--   (jamais envoyées seules) rangées par palier 0 à 4, une seule par palier et par dossier (double relance impossible, FD-04).
--   **Aucune colonne de frais** : aucun frais de relance (CPCE L. 111-8).
-- * Les **situations** sont choisies par la comptabilité (jamais déduites) ; historique en ajout seul (seule la fin se pose).
-- * Un **plan d'apurement** est proposé ou demandé, **signé par passkey** (preuve ajoutée une fois, recalculable) ; deux
--   échéances manquées → *proposition* de révocation, décision humaine.
-- * Défi et preuve de signature sont **génériques** (`objet_type`) : le lot P7 les réutilise pour l'IBAN de remboursement.
-- Aucun JSON, aucun CASCADE, RLS posée par `ent_rls_poser`.

-- ── Dossier de recouvrement ─────────────────────────────────────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_fin_dossier_recouvrement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    foyer_id UUID NOT NULL,
    etat TEXT NOT NULL DEFAULT 'ouvert' CHECK (etat IN ('ouvert', 'clos')),
    ouvert_le DATE NOT NULL,
    -- Point de départ du délai de prescription : plus ancienne échéance impayée du dossier (R-P14).
    plus_ancienne_echeance DATE NOT NULL,
    prescription_alerte_le DATE,
    clos_le DATE,
    clos_motif TEXT CHECK (clos_motif IS NULL OR length(clos_motif) <= 200),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_fin_dossier_recouvrement_foyer_fk FOREIGN KEY (etablissement_id, foyer_id)
        REFERENCES public.ent_foyer (etablissement_id, id),
    CONSTRAINT ent_fin_dossier_recouvrement_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_fin_dossier_recouvrement_clos_chk CHECK (etat = 'ouvert' OR clos_le IS NOT NULL)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_fin_dossier_recouvrement_ouvert_uq
    ON public.ent_fin_dossier_recouvrement (etablissement_id, foyer_id) WHERE etat = 'ouvert';

-- ── Relances (propositions) ─────────────────────────────────────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_fin_relance_parcours (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    dossier_id UUID NOT NULL,
    foyer_id UUID NOT NULL,
    palier SMALLINT NOT NULL CHECK (palier BETWEEN 0 AND 4),
    etat TEXT NOT NULL DEFAULT 'proposee' CHECK (etat IN ('proposee', 'envoyee', 'annulee')),
    montant_du_centimes BIGINT NOT NULL CHECK (montant_du_centimes > 0),
    jours_retard INTEGER NOT NULL CHECK (jours_retard >= -30),
    -- Jour d'envoi le plus tôt : hors vendredi soir et veille de férié pour les paliers 2 et 3 (S-176).
    envoi_prevu_le DATE NOT NULL,
    propose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    decide_par UUID,
    decide_le TIMESTAMPTZ,
    -- Les paliers 3 et 4 sont une décision de la direction (N3).
    decision_direction BOOLEAN NOT NULL DEFAULT false,
    motif_decision TEXT CHECK (motif_decision IS NULL OR length(motif_decision) <= 300),
    CONSTRAINT ent_fin_relance_parcours_dossier_fk FOREIGN KEY (etablissement_id, dossier_id)
        REFERENCES public.ent_fin_dossier_recouvrement (etablissement_id, id),
    CONSTRAINT ent_fin_relance_parcours_palier_uq UNIQUE (etablissement_id, dossier_id, palier),
    CONSTRAINT ent_fin_relance_parcours_n3_chk CHECK (palier < 3 OR etat <> 'envoyee' OR decision_direction),
    CONSTRAINT ent_fin_relance_parcours_decision_chk CHECK (etat = 'proposee' OR (decide_par IS NOT NULL AND decide_le IS NOT NULL)),
    CONSTRAINT ent_fin_relance_parcours_annulee_chk CHECK (etat <> 'annulee' OR motif_decision IS NOT NULL)
);
CREATE INDEX IF NOT EXISTS ent_fin_relance_parcours_etat_idx
    ON public.ent_fin_relance_parcours (etablissement_id, etat, envoi_prevu_le);

-- Une relance envoyée ne se modifie plus ; une proposition ne se supprime jamais (historique du dossier).
CREATE OR REPLACE FUNCTION public.ent_fin_relance_parcours_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_fin_relance_parcours : suppression interdite (historique du dossier)' USING ERRCODE = '23514';
    END IF;
    IF OLD.etat <> 'proposee' AND NEW.etat <> OLD.etat THEN
        RAISE EXCEPTION 'ent_fin_relance_parcours : une relance % ne change plus d''état', OLD.etat USING ERRCODE = '23514';
    END IF;
    IF NEW.palier <> OLD.palier OR NEW.dossier_id <> OLD.dossier_id OR NEW.foyer_id <> OLD.foyer_id THEN
        RAISE EXCEPTION 'ent_fin_relance_parcours : palier, dossier et foyer ne changent jamais' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_fin_relance_parcours_garde_trg ON public.ent_fin_relance_parcours;
CREATE TRIGGER ent_fin_relance_parcours_garde_trg BEFORE UPDATE OR DELETE ON public.ent_fin_relance_parcours
    FOR EACH ROW EXECUTE FUNCTION public.ent_fin_relance_parcours_garde();

-- ── Situations (choisies par la comptabilité, jamais déduites) ──────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_fin_situation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    foyer_id UUID NOT NULL,
    code TEXT NOT NULL CHECK (code IN ('oubli', 'contestation', 'plan', 'difficulte', 'deuil', 'conflit_parental', 'procedure', 'autre')),
    debut_le DATE NOT NULL,
    fin_le DATE,
    motif TEXT NOT NULL CHECK (length(btrim(motif)) BETWEEN 1 AND 300),
    choisie_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    close_par UUID,
    close_motif TEXT CHECK (close_motif IS NULL OR length(close_motif) <= 300),
    CONSTRAINT ent_fin_situation_foyer_fk FOREIGN KEY (etablissement_id, foyer_id)
        REFERENCES public.ent_foyer (etablissement_id, id),
    CONSTRAINT ent_fin_situation_fin_chk CHECK (fin_le IS NULL OR fin_le >= debut_le),
    CONSTRAINT ent_fin_situation_close_chk CHECK ((fin_le IS NULL) = (close_par IS NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_fin_situation_ouverte_uq
    ON public.ent_fin_situation (etablissement_id, foyer_id, code) WHERE fin_le IS NULL;
CREATE INDEX IF NOT EXISTS ent_fin_situation_foyer_idx ON public.ent_fin_situation (etablissement_id, foyer_id, debut_le DESC);

CREATE OR REPLACE FUNCTION public.ent_fin_situation_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_fin_situation : suppression interdite (historique)' USING ERRCODE = '23514';
    END IF;
    IF OLD.fin_le IS NOT NULL THEN
        RAISE EXCEPTION 'ent_fin_situation : une situation close ne se modifie plus' USING ERRCODE = '23514';
    END IF;
    IF NEW.code <> OLD.code OR NEW.foyer_id <> OLD.foyer_id OR NEW.debut_le <> OLD.debut_le OR NEW.motif <> OLD.motif
       OR NEW.choisie_par <> OLD.choisie_par THEN
        RAISE EXCEPTION 'ent_fin_situation : seule la fin se pose' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_fin_situation_garde_trg ON public.ent_fin_situation;
CREATE TRIGGER ent_fin_situation_garde_trg BEFORE UPDATE OR DELETE ON public.ent_fin_situation
    FOR EACH ROW EXECUTE FUNCTION public.ent_fin_situation_garde();

-- ── Plans d'apurement ───────────────────────────────────────────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_fin_plan (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    foyer_id UUID NOT NULL,
    payeur_user_id UUID NOT NULL,
    origine TEXT NOT NULL CHECK (origine IN ('comptabilite', 'famille')),
    etat TEXT NOT NULL CHECK (etat IN ('demande', 'propose', 'actif', 'honore', 'revoque', 'refuse', 'annule')),
    -- Demande en ligne du payeur : montant mensuel souhaité et jour du mois.
    demande_mensuel_centimes BIGINT CHECK (demande_mensuel_centimes IS NULL OR demande_mensuel_centimes > 0),
    demande_jour SMALLINT CHECK (demande_jour IS NULL OR demande_jour BETWEEN 1 AND 28),
    demande_message TEXT CHECK (demande_message IS NULL OR length(demande_message) <= 300),
    -- Dette couverte au moment de la proposition (fixée ensuite) et nombre d'échéances.
    total_centimes BIGINT CHECK (total_centimes IS NULL OR total_centimes > 0),
    nb_echeances INTEGER CHECK (nb_echeances IS NULL OR nb_echeances BETWEEN 2 AND 36),
    propose_par UUID,
    propose_le TIMESTAMPTZ,
    preuve_id UUID,
    signe_le TIMESTAMPTZ,
    -- Deux échéances manquées : proposition de révocation, jamais révocation automatique.
    revocation_proposee_le DATE,
    motif_etat TEXT CHECK (motif_etat IS NULL OR length(motif_etat) <= 300),
    etat_par UUID,
    etat_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_fin_plan_foyer_fk FOREIGN KEY (etablissement_id, foyer_id)
        REFERENCES public.ent_foyer (etablissement_id, id),
    CONSTRAINT ent_fin_plan_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_fin_plan_actif_preuve_chk CHECK (etat NOT IN ('actif', 'honore') OR preuve_id IS NOT NULL),
    CONSTRAINT ent_fin_plan_propose_chk CHECK (etat IN ('demande', 'refuse', 'annule') OR (total_centimes IS NOT NULL AND nb_echeances IS NOT NULL))
);
-- Un seul plan en cours (demandé, proposé ou actif) par payeur et par foyer.
CREATE UNIQUE INDEX IF NOT EXISTS ent_fin_plan_en_cours_uq
    ON public.ent_fin_plan (etablissement_id, foyer_id, payeur_user_id) WHERE etat IN ('demande', 'propose', 'actif');

CREATE TABLE IF NOT EXISTS public.ent_fin_plan_echeance (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    plan_id UUID NOT NULL,
    rang INTEGER NOT NULL CHECK (rang >= 1),
    date_echeance DATE NOT NULL,
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0),
    etat TEXT NOT NULL DEFAULT 'a_venir' CHECK (etat IN ('a_venir', 'payee', 'manquee')),
    CONSTRAINT ent_fin_plan_echeance_plan_fk FOREIGN KEY (etablissement_id, plan_id)
        REFERENCES public.ent_fin_plan (etablissement_id, id),
    CONSTRAINT ent_fin_plan_echeance_rang_uq UNIQUE (etablissement_id, plan_id, rang)
);

-- L'échéancier d'un plan proposé puis signé ne change plus (seul l'état d'une échéance évolue) ; jamais de suppression.
CREATE OR REPLACE FUNCTION public.ent_fin_plan_echeance_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_etat TEXT;
BEGIN
    IF TG_OP = 'DELETE' THEN
        SELECT etat INTO v_etat FROM public.ent_fin_plan WHERE etablissement_id = OLD.etablissement_id AND id = OLD.plan_id;
        IF v_etat IS DISTINCT FROM 'propose' AND v_etat IS DISTINCT FROM 'demande' THEN
            RAISE EXCEPTION 'ent_fin_plan_echeance : suppression interdite une fois le plan signé' USING ERRCODE = '23514';
        END IF;
        RETURN OLD;
    END IF;
    IF NEW.montant_centimes <> OLD.montant_centimes OR NEW.date_echeance <> OLD.date_echeance OR NEW.rang <> OLD.rang
       OR NEW.plan_id <> OLD.plan_id THEN
        RAISE EXCEPTION 'ent_fin_plan_echeance : l''échéancier ne se modifie pas (nouveau plan)' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_fin_plan_echeance_garde_trg ON public.ent_fin_plan_echeance;
CREATE TRIGGER ent_fin_plan_echeance_garde_trg BEFORE UPDATE OR DELETE ON public.ent_fin_plan_echeance
    FOR EACH ROW EXECUTE FUNCTION public.ent_fin_plan_echeance_garde();

-- Cycle de vie du plan : `actif` seulement par une preuve ; un plan honoré, révoqué, refusé ou annulé ne revient pas.
CREATE OR REPLACE FUNCTION public.ent_fin_plan_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_fin_plan : suppression interdite (reconnaissance de dette conservée)' USING ERRCODE = '23514';
    END IF;
    IF NEW.foyer_id <> OLD.foyer_id OR NEW.payeur_user_id <> OLD.payeur_user_id OR NEW.origine <> OLD.origine THEN
        RAISE EXCEPTION 'ent_fin_plan : foyer, payeur et origine ne changent jamais' USING ERRCODE = '23514';
    END IF;
    IF OLD.etat IN ('honore', 'revoque', 'refuse', 'annule') AND NEW.etat <> OLD.etat THEN
        RAISE EXCEPTION 'ent_fin_plan : un plan % ne change plus d''état', OLD.etat USING ERRCODE = '23514';
    END IF;
    IF OLD.etat = 'actif' AND (NEW.total_centimes IS DISTINCT FROM OLD.total_centimes
                               OR NEW.nb_echeances IS DISTINCT FROM OLD.nb_echeances OR NEW.preuve_id IS DISTINCT FROM OLD.preuve_id) THEN
        RAISE EXCEPTION 'ent_fin_plan : un plan signé ne se modifie pas' USING ERRCODE = '23514';
    END IF;
    IF NEW.etat = 'actif' AND OLD.etat <> 'actif' AND OLD.etat <> 'propose' THEN
        RAISE EXCEPTION 'ent_fin_plan : activation depuis % refusée', OLD.etat USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_fin_plan_garde_trg ON public.ent_fin_plan;
CREATE TRIGGER ent_fin_plan_garde_trg BEFORE UPDATE OR DELETE ON public.ent_fin_plan
    FOR EACH ROW EXECUTE FUNCTION public.ent_fin_plan_garde();

-- ── Signature par passkey (générique : plan d'apurement, IBAN de remboursement du lot P7) ───────────────────────
CREATE TABLE IF NOT EXISTS public.ent_fin_signature_defi (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    objet_type TEXT NOT NULL CHECK (objet_type IN ('plan', 'remboursement')),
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
CREATE INDEX IF NOT EXISTS ent_fin_signature_defi_objet_idx ON public.ent_fin_signature_defi (etablissement_id, objet_type, objet_id);

CREATE TABLE IF NOT EXISTS public.ent_fin_signature_preuve (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    objet_type TEXT NOT NULL CHECK (objet_type IN ('plan', 'remboursement')),
    objet_id UUID NOT NULL,
    signataire_user_id UUID NOT NULL,
    texte_version TEXT NOT NULL CHECK (length(texte_version) BETWEEN 1 AND 40),
    -- Texte exact présenté (aucune donnée bancaire en clair : IBAN masqué, empreinte HMAC dans le haché) et son haché.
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
CREATE INDEX IF NOT EXISTS ent_fin_signature_preuve_objet_idx ON public.ent_fin_signature_preuve (etablissement_id, objet_type, objet_id);

CREATE OR REPLACE FUNCTION public.ent_fin_signature_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION '% : ajout seul (preuve de signature)', TG_TABLE_NAME USING ERRCODE = '23514';
END;
$$;
DROP TRIGGER IF EXISTS ent_fin_signature_preuve_ajout_seul_trg ON public.ent_fin_signature_preuve;
CREATE TRIGGER ent_fin_signature_preuve_ajout_seul_trg BEFORE UPDATE OR DELETE ON public.ent_fin_signature_preuve
    FOR EACH ROW EXECUTE FUNCTION public.ent_fin_signature_ajout_seul();

SELECT public.ent_rls_poser(ARRAY[
    'ent_fin_dossier_recouvrement', 'ent_fin_relance_parcours', 'ent_fin_situation', 'ent_fin_plan', 'ent_fin_plan_echeance',
    'ent_fin_signature_defi', 'ent_fin_signature_preuve']);
