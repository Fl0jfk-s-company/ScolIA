-- 2985 — Socle 49 (paie), lot RH2b : renouvellement de l'essai, ruptures et fins de contrat, avenant de durée appliqué,
-- protection contre la suppression d'un contrat ou d'un avenant signé (`docs/socles/49_PAIE.md` §20.2, RHP-126, RHP-127).
-- Additive et rejouable. Les fonctions fixent leur `search_path` (garde T1).

ALTER TABLE public.ent_rh_contrat ADD COLUMN IF NOT EXISTS essai_renouvele_fin DATE;
ALTER TABLE public.ent_rh_contrat ADD COLUMN IF NOT EXISTS fin_motif TEXT;
-- Une fin peut être ANNONCÉE (préavis : le contrat reste en cours jusqu'à `fin_le`) ou constatée (état rompu ou terminé).
ALTER TABLE public.ent_rh_contrat DROP CONSTRAINT IF EXISTS ent_rh_contrat_fin_chk;
ALTER TABLE public.ent_rh_contrat DROP CONSTRAINT IF EXISTS ent_rh_contrat_fin_motif_chk;
ALTER TABLE public.ent_rh_contrat ADD CONSTRAINT ent_rh_contrat_fin_chk CHECK (
    (etat NOT IN ('rompu', 'termine') OR fin_le IS NOT NULL)
    AND ((fin_le IS NULL) = (fin_motif IS NULL))
    AND (fin_motif IS NULL OR fin_motif IN (
        'echeance_terme', 'demission', 'licenciement', 'rupture_conventionnelle', 'rupture_periode_essai',
        'rupture_anticipee_cdd', 'depart_retraite', 'autre')));
-- La période d'un contrat vivant s'arrête à la fin annoncée, sinon à son terme : un nouveau contrat peut suivre le préavis.
ALTER TABLE public.ent_rh_contrat DROP CONSTRAINT IF EXISTS ent_rh_contrat_pas_de_chevauchement;
ALTER TABLE public.ent_rh_contrat ADD CONSTRAINT ent_rh_contrat_pas_de_chevauchement
    EXCLUDE USING gist (etablissement_id WITH =, salarie_id WITH =, daterange(du, COALESCE(fin_le, au), '[]') WITH &&)
    WHERE (etat IN ('prepare', 'signe', 'en_cours'));
-- Avenant de durée : date d'application du nouveau terme (au plus tôt à sa date d'effet).
ALTER TABLE public.ent_rh_avenant ADD COLUMN IF NOT EXISTS applique_le DATE;
ALTER TABLE public.ent_rh_contrat DROP CONSTRAINT IF EXISTS ent_rh_contrat_essai_renouvele_chk;
ALTER TABLE public.ent_rh_contrat ADD CONSTRAINT ent_rh_contrat_essai_renouvele_chk CHECK (
    essai_renouvele_fin IS NULL OR (essai_fin IS NOT NULL AND essai_renouvele_fin > essai_fin));

-- Contenu immuable une fois signé ; seuls changent l'état (rompu, terminé), la fin, le renouvellement de l'essai et, par un
-- avenant de durée SIGNÉ, le terme.
CREATE OR REPLACE FUNCTION public.ent_trg_rh_contrat_immuable() RETURNS trigger AS $$
BEGIN
    IF OLD.etat <> 'prepare' AND NEW.etat = 'prepare' THEN
        RAISE EXCEPTION 'contrat signé : retour à l''état préparé interdit';
    END IF;
    IF OLD.etat <> 'prepare' AND (
        NEW.essai_fin IS DISTINCT FROM OLD.essai_fin OR NEW.terme_imprecis IS DISTINCT FROM OLD.terme_imprecis
        OR NEW.type_contrat IS DISTINCT FROM OLD.type_contrat OR NEW.motif_cdd IS DISTINCT FROM OLD.motif_cdd
        OR NEW.remplace_salarie_id IS DISTINCT FROM OLD.remplace_salarie_id OR NEW.du IS DISTINCT FROM OLD.du
        OR NEW.quotite_bps IS DISTINCT FROM OLD.quotite_bps
        OR NEW.duree_hebdo_minutes IS DISTINCT FROM OLD.duree_hebdo_minutes
        OR NEW.anciennete_du IS DISTINCT FROM OLD.anciennete_du OR NEW.salarie_id IS DISTINCT FROM OLD.salarie_id
        OR NEW.signe_salarie_le IS DISTINCT FROM OLD.signe_salarie_le
        OR NEW.signe_employeur_le IS DISTINCT FROM OLD.signe_employeur_le) THEN
        RAISE EXCEPTION 'contrat signé : contenu immuable (passer par un avenant)';
    END IF;
    IF OLD.etat <> 'prepare' AND NEW.au IS DISTINCT FROM OLD.au AND NOT EXISTS (
        SELECT 1 FROM public.ent_rh_avenant a WHERE a.etablissement_id = OLD.etablissement_id AND a.contrat_id = OLD.id
           AND a.objet = 'duree' AND a.signe_le IS NOT NULL AND a.nouveau_terme = NEW.au) THEN
        RAISE EXCEPTION 'contrat signé : le terme ne change que par un avenant de durée signé';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

-- Un contrat signé (ou rompu, terminé) et un avenant signé ne se suppriment jamais (preuve et registre du personnel).
CREATE OR REPLACE FUNCTION public.ent_trg_rh_pas_de_suppression() RETURNS trigger AS $$
BEGIN
    IF TG_TABLE_NAME = 'ent_rh_contrat' AND OLD.etat IN ('prepare', 'annule') THEN
        RETURN OLD;
    END IF;
    IF TG_TABLE_NAME = 'ent_rh_avenant' AND OLD.signe_le IS NULL THEN
        RETURN OLD;
    END IF;
    RAISE EXCEPTION '% signé : suppression interdite', TG_TABLE_NAME;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

DROP TRIGGER IF EXISTS ent_rh_contrat_pas_de_suppression ON public.ent_rh_contrat;
CREATE TRIGGER ent_rh_contrat_pas_de_suppression BEFORE DELETE ON public.ent_rh_contrat
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_pas_de_suppression();
DROP TRIGGER IF EXISTS ent_rh_avenant_pas_de_suppression ON public.ent_rh_avenant;
CREATE TRIGGER ent_rh_avenant_pas_de_suppression BEFORE DELETE ON public.ent_rh_avenant
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_pas_de_suppression();

ALTER TABLE public.ent_rh_journal DROP CONSTRAINT IF EXISTS ent_rh_journal_action_check;
ALTER TABLE public.ent_rh_journal ADD CONSTRAINT ent_rh_journal_action_check CHECK (action IN (
    'employeur_declare', 'salarie_enrole', 'nir_lu', 'iban_lu', 'iban_demande', 'iban_valide', 'iban_refuse',
    'pieces_parametrees', 'piece_deposee', 'piece_retiree', 'dossier_lu',
    'contrat_prepare', 'contrat_signe', 'contrat_annule', 'avenant_prepare', 'avenant_signe', 'remuneration_fixee',
    'remuneration_lue', 'essai_renouvele', 'contrat_termine', 'contrat_rompu', 'terme_modifie', 'fin_annoncee'));
