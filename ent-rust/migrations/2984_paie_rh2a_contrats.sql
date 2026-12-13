-- 2984 — Socle 49 (paie et administration du personnel), lot RH2a : contrats, avenants, rémunération de référence
-- (`docs/socles/49_PAIE.md` §25, RHP-118, RHP-119, RHP-120, RHP-123, RHP-124, RHP-125, RHP-132). Un contrat SIGNÉ est
-- immuable (déclencheur) ; un seul contrat actif à la fois par salarié (exclusion). Montants en centimes, quotité en points
-- de base (10 000 = 100 %) : jamais de flottant. Aucune colonne JSON ni tableau (D-036). Additive et rejouable.

-- Les exclusions ci-dessous combinent l'égalité d'uuid et le chevauchement de périodes (précédents : 2302, 2386, 2641).
CREATE EXTENSION IF NOT EXISTS btree_gist;

-- ───────────────────────── 1. Contrat ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_rh_contrat (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    salarie_id UUID NOT NULL,
    type_contrat TEXT NOT NULL CHECK (type_contrat IN ('cdi', 'cdd', 'alternance', 'vacation', 'autre')),
    motif_cdd TEXT CHECK (motif_cdd IS NULL OR motif_cdd IN (
        'remplacement', 'accroissement_temporaire', 'saisonnier', 'usage', 'objet_defini')),
    remplace_salarie_id UUID,
    du DATE NOT NULL,
    au DATE,
    terme_imprecis BOOLEAN NOT NULL DEFAULT false,
    quotite_bps INT NOT NULL CHECK (quotite_bps BETWEEN 1 AND 10000),
    duree_hebdo_minutes INT CHECK (duree_hebdo_minutes IS NULL OR duree_hebdo_minutes BETWEEN 1 AND 3000),
    anciennete_du DATE NOT NULL,
    essai_fin DATE,
    document_id UUID,
    etat TEXT NOT NULL DEFAULT 'prepare' CHECK (etat IN ('prepare', 'signe', 'en_cours', 'rompu', 'termine', 'annule')),
    signe_salarie_le DATE,
    signe_employeur_le DATE,
    signe_par_user_id UUID REFERENCES public.ent_user (id),
    fin_le DATE,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_contrat_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_contrat_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_contrat_remplace_fk FOREIGN KEY (etablissement_id, remplace_salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_contrat_document_fk FOREIGN KEY (etablissement_id, document_id)
        REFERENCES public.ent_doc_document (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_contrat_dates_chk CHECK (au IS NULL OR au >= du),
    -- RR-11 : un CDD a un motif et un terme (précis, ou imprécis pour les seuls motifs qui l'admettent) ; les autres types n'ont pas de motif.
    CONSTRAINT ent_rh_contrat_cdd_chk CHECK (
        (type_contrat = 'cdd' AND motif_cdd IS NOT NULL AND (au IS NOT NULL OR terme_imprecis))
        OR (type_contrat <> 'cdd' AND motif_cdd IS NULL AND NOT terme_imprecis)),
    CONSTRAINT ent_rh_contrat_terme_imprecis_chk CHECK (
        NOT terme_imprecis OR motif_cdd IN ('remplacement', 'objet_defini')),
    CONSTRAINT ent_rh_contrat_remplacement_chk CHECK ((motif_cdd = 'remplacement') = (remplace_salarie_id IS NOT NULL)),
    CONSTRAINT ent_rh_contrat_cdi_chk CHECK (type_contrat <> 'cdi' OR au IS NULL),
    CONSTRAINT ent_rh_contrat_essai_chk CHECK (essai_fin IS NULL OR essai_fin >= du),
    CONSTRAINT ent_rh_contrat_signature_chk CHECK (
        etat = 'annule'
        OR (etat = 'prepare' AND signe_par_user_id IS NULL)
        OR (etat NOT IN ('prepare', 'annule') AND signe_salarie_le IS NOT NULL AND signe_employeur_le IS NOT NULL
            AND signe_par_user_id IS NOT NULL)),
    CONSTRAINT ent_rh_contrat_fin_chk CHECK ((etat IN ('rompu', 'termine')) = (fin_le IS NOT NULL))
);
-- Un seul contrat vivant (préparé, signé, en cours) à la fois par salarié sur une même période.
DO $$ BEGIN
    ALTER TABLE public.ent_rh_contrat ADD CONSTRAINT ent_rh_contrat_pas_de_chevauchement
        EXCLUDE USING gist (etablissement_id WITH =, salarie_id WITH =, daterange(du, au, '[]') WITH &&)
        WHERE (etat IN ('prepare', 'signe', 'en_cours'));
EXCEPTION WHEN duplicate_object OR duplicate_table THEN NULL; END $$;
CREATE INDEX IF NOT EXISTS ent_rh_contrat_salarie_idx ON public.ent_rh_contrat (etablissement_id, salarie_id, du);

-- Immuabilité : un contrat signé ne change plus de contenu ; seuls l'état (vers en cours, rompu, terminé), la fin et le
-- document peuvent évoluer.
CREATE OR REPLACE FUNCTION public.ent_trg_rh_contrat_immuable() RETURNS trigger AS $$
BEGIN
    -- Un contrat signé ne redevient pas « préparé » (il serait modifiable puis signé de nouveau sans avenant).
    IF OLD.etat <> 'prepare' AND NEW.etat = 'prepare' THEN
        RAISE EXCEPTION 'contrat signé : retour à l''état préparé interdit';
    END IF;
    IF OLD.etat <> 'prepare' AND (
        NEW.essai_fin IS DISTINCT FROM OLD.essai_fin OR NEW.terme_imprecis IS DISTINCT FROM OLD.terme_imprecis
        OR NEW.type_contrat IS DISTINCT FROM OLD.type_contrat OR NEW.motif_cdd IS DISTINCT FROM OLD.motif_cdd
        OR NEW.remplace_salarie_id IS DISTINCT FROM OLD.remplace_salarie_id OR NEW.du IS DISTINCT FROM OLD.du
        OR NEW.au IS DISTINCT FROM OLD.au OR NEW.quotite_bps IS DISTINCT FROM OLD.quotite_bps
        OR NEW.duree_hebdo_minutes IS DISTINCT FROM OLD.duree_hebdo_minutes
        OR NEW.anciennete_du IS DISTINCT FROM OLD.anciennete_du OR NEW.salarie_id IS DISTINCT FROM OLD.salarie_id
        OR NEW.signe_salarie_le IS DISTINCT FROM OLD.signe_salarie_le
        OR NEW.signe_employeur_le IS DISTINCT FROM OLD.signe_employeur_le) THEN
        RAISE EXCEPTION 'contrat signé : contenu immuable (passer par un avenant)';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

DROP TRIGGER IF EXISTS ent_rh_contrat_immuable ON public.ent_rh_contrat;
CREATE TRIGGER ent_rh_contrat_immuable BEFORE UPDATE ON public.ent_rh_contrat
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_contrat_immuable();

-- ───────────────────────── 2. Avenant ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_rh_avenant (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    contrat_id UUID NOT NULL,
    effet_le DATE NOT NULL,
    objet TEXT NOT NULL CHECK (objet IN ('quotite', 'poste', 'classification', 'remuneration', 'duree', 'autre')),
    nouvelle_quotite_bps INT CHECK (nouvelle_quotite_bps IS NULL OR nouvelle_quotite_bps BETWEEN 1 AND 10000),
    nouveau_terme DATE,
    document_id UUID,
    signe_le DATE,
    signe_par_user_id UUID REFERENCES public.ent_user (id),
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_avenant_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_avenant_contrat_fk FOREIGN KEY (etablissement_id, contrat_id)
        REFERENCES public.ent_rh_contrat (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_avenant_document_fk FOREIGN KEY (etablissement_id, document_id)
        REFERENCES public.ent_doc_document (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_avenant_objet_chk CHECK (
        (objet <> 'quotite' OR nouvelle_quotite_bps IS NOT NULL) AND (objet <> 'duree' OR nouveau_terme IS NOT NULL)),
    CONSTRAINT ent_rh_avenant_signature_chk CHECK ((signe_le IS NULL) = (signe_par_user_id IS NULL))
);
CREATE INDEX IF NOT EXISTS ent_rh_avenant_contrat_idx ON public.ent_rh_avenant (etablissement_id, contrat_id, effet_le);

-- ───────────────────────── 3. Rémunération de référence (restreinte) ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_rh_remuneration (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    contrat_id UUID NOT NULL,
    du DATE NOT NULL,
    au DATE,
    salaire_base_mensuel_centimes BIGINT NOT NULL CHECK (salaire_base_mensuel_centimes > 0),
    taux_horaire_centimes BIGINT CHECK (taux_horaire_centimes IS NULL OR taux_horaire_centimes > 0),
    decide_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    decide_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_remuneration_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_remuneration_contrat_fk FOREIGN KEY (etablissement_id, contrat_id)
        REFERENCES public.ent_rh_contrat (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_remuneration_dates_chk CHECK (au IS NULL OR au >= du)
);
DO $$ BEGIN
    ALTER TABLE public.ent_rh_remuneration ADD CONSTRAINT ent_rh_remuneration_pas_de_chevauchement
        EXCLUDE USING gist (etablissement_id WITH =, contrat_id WITH =, daterange(du, au, '[]') WITH &&);
EXCEPTION WHEN duplicate_object OR duplicate_table THEN NULL; END $$;

-- ───────────────────────── 4. Journal : nouveaux gestes et détail (type de contrat, nature) ─────────────────────────
ALTER TABLE public.ent_rh_journal ADD COLUMN IF NOT EXISTS detail TEXT CHECK (detail IS NULL OR detail ~ '^[a-z0-9_.-]{1,40}$');
ALTER TABLE public.ent_rh_journal DROP CONSTRAINT IF EXISTS ent_rh_journal_action_check;
ALTER TABLE public.ent_rh_journal ADD CONSTRAINT ent_rh_journal_action_check CHECK (action IN (
    'employeur_declare', 'salarie_enrole', 'nir_lu', 'iban_lu', 'iban_demande', 'iban_valide', 'iban_refuse',
    'pieces_parametrees', 'piece_deposee', 'piece_retiree', 'dossier_lu',
    'contrat_prepare', 'contrat_signe', 'contrat_annule', 'avenant_prepare', 'avenant_signe', 'remuneration_fixee',
    'remuneration_lue'));

SELECT ent_rls_poser(ARRAY['ent_rh_contrat', 'ent_rh_avenant', 'ent_rh_remuneration']);
