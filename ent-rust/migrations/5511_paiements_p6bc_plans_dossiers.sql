-- 5511 — Socle 25 (paiements), lots P6b « plans d'apurement signés » et P6c « médiation, mise en demeure, injonction »
-- (`25_PAIEMENTS.md` §9 ; R-F20, R-P14). Aucun JSON, aucun CASCADE, RLS.
--
-- * Plan d'apurement : proposé par la comptabilité (ou demandé par le payeur), **accepté et signé par le payeur** (texte exact
--   conservé par empreinte : il vaut reconnaissance de dette [NV juriste]). Une fois signé, il ouvre la situation « plan » du foyer
--   (les relances sont suspendues). Deux échéances manquées → **proposition** de révocation, jamais de révocation seule.
-- * Dossier : mise en demeure, médiation, injonction de payer. **Décidé par la direction (N3)**, jamais envoyé ni déposé seul :
--   l'envoi et le dépôt sont constatés par un geste humain avec référence. Aucune société de recouvrement n'est branchée.
--   Après régularisation, les textes libres du dossier sont effacés (durée de conservation à valider par le DPO).

CREATE TABLE IF NOT EXISTS public.ent_pay_plan (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    numero BIGINT NOT NULL CHECK (numero >= 1),
    foyer_id UUID NOT NULL REFERENCES public.ent_foyer (id),
    origine TEXT NOT NULL CHECK (origine IN ('comptabilite', 'famille')),
    statut TEXT NOT NULL DEFAULT 'propose' CHECK (statut IN ('demande', 'propose', 'actif', 'revocation_proposee', 'termine', 'revoque', 'refuse')),
    total_centimes BIGINT NOT NULL CHECK (total_centimes > 0 AND total_centimes <= 100000000),
    nb_echeances INTEGER NOT NULL CHECK (nb_echeances BETWEEN 2 AND 36),
    premiere_echeance DATE NOT NULL,
    texte TEXT NOT NULL CHECK (length(texte) BETWEEN 1 AND 4000),
    texte_sha256 TEXT NOT NULL CHECK (texte_sha256 ~ '^[0-9a-f]{64}$'),
    propose_par UUID REFERENCES public.ent_user (id),
    demande_par UUID REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    signe_par UUID REFERENCES public.ent_user (id),
    signe_le TIMESTAMPTZ,
    situation_id UUID REFERENCES public.ent_pay_situation (id),
    revocation_proposee_le TIMESTAMPTZ,
    maintenu_le TIMESTAMPTZ,
    clos_par UUID REFERENCES public.ent_user (id),
    clos_le TIMESTAMPTZ,
    motif_cloture TEXT CHECK (motif_cloture IS NULL OR length(btrim(motif_cloture)) BETWEEN 1 AND 300),
    CONSTRAINT ent_pay_plan_numero_uq UNIQUE (etablissement_id, numero),
    CONSTRAINT ent_pay_plan_signature_chk CHECK ((signe_par IS NULL) = (signe_le IS NULL)),
    CONSTRAINT ent_pay_plan_actif_signe_chk CHECK (statut NOT IN ('actif', 'revocation_proposee', 'termine') OR signe_le IS NOT NULL),
    CONSTRAINT ent_pay_plan_cloture_chk CHECK (statut NOT IN ('revoque', 'refuse', 'termine') OR (clos_le IS NOT NULL AND motif_cloture IS NOT NULL))
);
-- Un seul plan vivant par foyer.
CREATE UNIQUE INDEX IF NOT EXISTS ent_pay_plan_vivant_uq ON public.ent_pay_plan (etablissement_id, foyer_id)
    WHERE statut IN ('demande', 'propose', 'actif', 'revocation_proposee');

CREATE TABLE IF NOT EXISTS public.ent_pay_plan_echeance (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    plan_id UUID NOT NULL REFERENCES public.ent_pay_plan (id),
    rang INTEGER NOT NULL CHECK (rang >= 1),
    date_echeance DATE NOT NULL,
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0),
    manquee_le DATE,
    CONSTRAINT ent_pay_plan_echeance_rang_uq UNIQUE (plan_id, rang)
);

CREATE OR REPLACE FUNCTION public.ent_pay_plan_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_pay_plan : suppression interdite' USING ERRCODE = '23514';
    END IF;
    IF OLD.statut IN ('termine', 'revoque', 'refuse') THEN
        RAISE EXCEPTION 'ent_pay_plan : un plan % ne change plus', OLD.statut USING ERRCODE = '23514';
    END IF;
    IF NEW.id <> OLD.id OR NEW.etablissement_id <> OLD.etablissement_id OR NEW.numero <> OLD.numero OR NEW.foyer_id <> OLD.foyer_id
       OR NEW.origine <> OLD.origine OR NEW.total_centimes <> OLD.total_centimes OR NEW.nb_echeances <> OLD.nb_echeances
       OR NEW.premiere_echeance <> OLD.premiere_echeance OR NEW.texte <> OLD.texte OR NEW.texte_sha256 <> OLD.texte_sha256 THEN
        RAISE EXCEPTION 'ent_pay_plan : les termes d''un plan ne changent pas (un nouveau plan remplace l''ancien)' USING ERRCODE = '23514';
    END IF;
    IF OLD.signe_le IS NOT NULL AND (NEW.signe_le IS DISTINCT FROM OLD.signe_le OR NEW.signe_par IS DISTINCT FROM OLD.signe_par) THEN
        RAISE EXCEPTION 'ent_pay_plan : la signature ne change pas' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_pay_plan_garde_trg ON public.ent_pay_plan;
CREATE TRIGGER ent_pay_plan_garde_trg BEFORE UPDATE OR DELETE ON public.ent_pay_plan
    FOR EACH ROW EXECUTE FUNCTION public.ent_pay_plan_garde();

CREATE OR REPLACE FUNCTION public.ent_pay_plan_echeance_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_pay_plan_echeance : suppression interdite' USING ERRCODE = '23514';
    END IF;
    IF NEW.id <> OLD.id OR NEW.plan_id <> OLD.plan_id OR NEW.rang <> OLD.rang OR NEW.date_echeance <> OLD.date_echeance
       OR NEW.montant_centimes <> OLD.montant_centimes OR (OLD.manquee_le IS NOT NULL AND NEW.manquee_le IS DISTINCT FROM OLD.manquee_le) THEN
        RAISE EXCEPTION 'ent_pay_plan_echeance : seule la constatation d''un manquement s''ajoute' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_pay_plan_echeance_garde_trg ON public.ent_pay_plan_echeance;
CREATE TRIGGER ent_pay_plan_echeance_garde_trg BEFORE UPDATE OR DELETE ON public.ent_pay_plan_echeance
    FOR EACH ROW EXECUTE FUNCTION public.ent_pay_plan_echeance_garde();

-- ── Dossiers de recouvrement (mise en demeure, médiation, injonction) ───────────────────────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_pay_dossier (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    numero BIGINT NOT NULL CHECK (numero >= 1),
    foyer_id UUID NOT NULL REFERENCES public.ent_foyer (id),
    nature TEXT NOT NULL CHECK (nature IN ('mise_en_demeure', 'mediation', 'injonction')),
    statut TEXT NOT NULL DEFAULT 'prepare' CHECK (statut IN ('prepare', 'decide', 'envoye', 'depose', 'clos')),
    montant_du_centimes BIGINT NOT NULL CHECK (montant_du_centimes > 0),
    -- Pièces réunies (liste libre, effacée après régularisation) et note de préparation.
    pieces TEXT CHECK (pieces IS NULL OR length(pieces) <= 2000),
    note TEXT CHECK (note IS NULL OR length(note) <= 1000),
    prepare_par UUID NOT NULL REFERENCES public.ent_user (id),
    prepare_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    decide_par UUID REFERENCES public.ent_user (id),
    decide_le TIMESTAMPTZ,
    motif_decision TEXT CHECK (motif_decision IS NULL OR length(btrim(motif_decision)) BETWEEN 1 AND 300),
    -- Envoi (mise en demeure, médiation : `lrar` ou `simple`) ou dépôt (injonction : `greffe`) constaté par un geste humain.
    mode_envoi TEXT CHECK (mode_envoi IS NULL OR mode_envoi IN ('lrar', 'simple', 'greffe')),
    reference_envoi TEXT CHECK (reference_envoi IS NULL OR length(btrim(reference_envoi)) BETWEEN 1 AND 120),
    envoye_par UUID REFERENCES public.ent_user (id),
    envoye_le TIMESTAMPTZ,
    clos_par UUID REFERENCES public.ent_user (id),
    clos_le TIMESTAMPTZ,
    issue TEXT CHECK (issue IS NULL OR issue IN ('regularise', 'plan', 'abandonne', 'judiciaire')),
    purge_le TIMESTAMPTZ,
    CONSTRAINT ent_pay_dossier_numero_uq UNIQUE (etablissement_id, numero),
    CONSTRAINT ent_pay_dossier_decision_chk CHECK (statut IN ('prepare', 'clos') OR (decide_par IS NOT NULL AND decide_le IS NOT NULL AND motif_decision IS NOT NULL)),
    CONSTRAINT ent_pay_dossier_envoi_chk CHECK (statut NOT IN ('envoye', 'depose') OR (envoye_le IS NOT NULL AND mode_envoi IS NOT NULL AND reference_envoi IS NOT NULL)),
    CONSTRAINT ent_pay_dossier_clos_chk CHECK ((statut = 'clos') = (clos_le IS NOT NULL AND issue IS NOT NULL AND clos_par IS NOT NULL)),
    CONSTRAINT ent_pay_dossier_purge_chk CHECK (purge_le IS NULL OR (statut = 'clos' AND pieces IS NULL AND note IS NULL))
);
CREATE INDEX IF NOT EXISTS ent_pay_dossier_foyer_idx ON public.ent_pay_dossier (etablissement_id, foyer_id, prepare_le DESC);

CREATE OR REPLACE FUNCTION public.ent_pay_dossier_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_pay_dossier : suppression interdite' USING ERRCODE = '23514';
    END IF;
    IF NEW.id <> OLD.id OR NEW.etablissement_id <> OLD.etablissement_id OR NEW.numero <> OLD.numero OR NEW.foyer_id <> OLD.foyer_id
       OR NEW.nature <> OLD.nature OR NEW.montant_du_centimes <> OLD.montant_du_centimes OR NEW.prepare_par <> OLD.prepare_par THEN
        RAISE EXCEPTION 'ent_pay_dossier : nature, foyer et montant ne changent pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.statut = 'clos' AND (NEW.statut <> 'clos' OR NEW.issue IS DISTINCT FROM OLD.issue OR NEW.clos_le IS DISTINCT FROM OLD.clos_le
       OR (OLD.purge_le IS NOT NULL AND NEW.purge_le IS DISTINCT FROM OLD.purge_le)) THEN
        RAISE EXCEPTION 'ent_pay_dossier : un dossier clos ne se rouvre pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.decide_le IS NOT NULL AND NEW.decide_par IS DISTINCT FROM OLD.decide_par THEN
        RAISE EXCEPTION 'ent_pay_dossier : la décision ne change pas' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_pay_dossier_garde_trg ON public.ent_pay_dossier;
CREATE TRIGGER ent_pay_dossier_garde_trg BEFORE UPDATE OR DELETE ON public.ent_pay_dossier
    FOR EACH ROW EXECUTE FUNCTION public.ent_pay_dossier_garde();

SELECT public.ent_rls_poser(ARRAY['ent_pay_plan', 'ent_pay_plan_echeance', 'ent_pay_dossier']);
