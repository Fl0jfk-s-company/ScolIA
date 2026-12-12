-- 3061 — Socle 49 (paie), lot RH23 : régime d'un engagement (`docs/socles/49_PAIE.md` §36.4, §36.10 ; RHP-340 à 342, 360, 364,
-- 367, 368). Chaque engagement du socle 6 (`ent_agent_engagement`) reçoit un régime qui dit ce que ScolIA fait pour lui :
-- paie, suivi + état, suivi seul, rien. Le régime est PROPOSÉ par déduction puis CONFIRMÉ par la gestion (jamais deviné en silence).
-- Un changement de régime clôt l'ancien à une date et en ouvre un autre : jamais de réécriture (E5).
-- R-RH81 : aucune rémunération pour un agent public, un fonctionnaire territorial, un volontaire ou un bénévole (garde de schéma).
-- Aucune colonne JSON ni tableau (D-036). Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_rh_regime_engagement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    engagement_id UUID NOT NULL,
    du DATE NOT NULL,
    au DATE,
    regime_juridique TEXT NOT NULL CHECK (regime_juridique IN (
        'droit_prive_ccn', 'droit_prive_code_travail', 'droit_public_contractuel', 'agent_public_etat',
        'fonctionnaire_territorial', 'maitre_agree_contrat_simple', 'volontaire', 'benevole')),
    payeur_type TEXT NOT NULL CHECK (payeur_type IN (
        'organisme_gestion', 'etat_rectorat', 'etat_dsden', 'eple_mutualisateur', 'eple_lui_meme',
        'dgfip_paye_a_facon', 'collectivite', 'aucun')),
    -- Organisme du socle 4 (`ent_organisme`) : la table n'existe pas encore, pas de clé étrangère.
    payeur_organisme_id UUID,
    traitement TEXT NOT NULL CHECK (traitement IN ('paie', 'suivi_etat', 'suivi', 'rien')),
    idcc TEXT CHECK (idcc IS NULL OR idcc = '3218'),
    -- Régime local d'Alsace-Moselle : refusé tant que le réglage S-4941 est désactivé.
    alsace_moselle BOOLEAN NOT NULL DEFAULT false CHECK (alsace_moselle = false),
    etat TEXT NOT NULL DEFAULT 'propose' CHECK (etat IN ('propose', 'confirme')),
    propose_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    propose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    confirme_par_user_id UUID REFERENCES public.ent_user (id),
    confirme_le TIMESTAMPTZ,
    CONSTRAINT ent_rh_regime_engagement_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_regime_engagement_engagement_fk FOREIGN KEY (etablissement_id, engagement_id)
        REFERENCES public.ent_agent_engagement (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_regime_engagement_dates_chk CHECK (au IS NULL OR au >= du),
    -- V1 : la seule paie de ScolIA est celle de l'organisme de gestion (OGEC).
    CONSTRAINT ent_rh_regime_engagement_paie_chk CHECK (traitement <> 'paie' OR payeur_type = 'organisme_gestion'),
    -- R-RH81 : ni paie ni état pour un agent public, territorial, volontaire ou bénévole ; volontaire et bénévole : suivi ou rien.
    CONSTRAINT ent_rh_regime_engagement_public_chk CHECK (
        regime_juridique NOT IN ('agent_public_etat', 'fonctionnaire_territorial', 'volontaire', 'benevole')
        OR traitement <> 'paie'),
    CONSTRAINT ent_rh_regime_engagement_benevole_chk CHECK (
        regime_juridique NOT IN ('volontaire', 'benevole') OR traitement IN ('suivi', 'rien')),
    CONSTRAINT ent_rh_regime_engagement_paie_droit_prive_chk CHECK (
        traitement <> 'paie' OR regime_juridique IN ('droit_prive_ccn', 'droit_prive_code_travail', 'maitre_agree_contrat_simple')),
    CONSTRAINT ent_rh_regime_engagement_idcc_chk CHECK (idcc IS NULL OR regime_juridique = 'droit_prive_ccn'),
    CONSTRAINT ent_rh_regime_engagement_confirme_chk CHECK (
        (etat = 'confirme') = (confirme_par_user_id IS NOT NULL AND confirme_le IS NOT NULL))
);
DO $$ BEGIN
    ALTER TABLE public.ent_rh_regime_engagement ADD CONSTRAINT ent_rh_regime_engagement_pas_de_chevauchement
        EXCLUDE USING gist (etablissement_id WITH =, engagement_id WITH =, daterange(du, au, '[]') WITH &&);
EXCEPTION WHEN duplicate_object OR duplicate_table THEN NULL; END $$;
CREATE INDEX IF NOT EXISTS ent_rh_regime_engagement_idx ON public.ent_rh_regime_engagement (etablissement_id, engagement_id, du);

-- Un régime confirmé ne se réécrit pas : seul sa date de fin peut être posée (clôture), une seule fois ; jamais de suppression.
CREATE OR REPLACE FUNCTION public.ent_trg_rh_regime_engagement_immuable() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'un régime d''engagement ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.etat = 'confirme' AND (
        NEW.engagement_id IS DISTINCT FROM OLD.engagement_id OR NEW.du IS DISTINCT FROM OLD.du
        OR NEW.regime_juridique IS DISTINCT FROM OLD.regime_juridique OR NEW.payeur_type IS DISTINCT FROM OLD.payeur_type
        OR NEW.payeur_organisme_id IS DISTINCT FROM OLD.payeur_organisme_id OR NEW.traitement IS DISTINCT FROM OLD.traitement
        OR NEW.idcc IS DISTINCT FROM OLD.idcc OR NEW.etat IS DISTINCT FROM OLD.etat
        OR NEW.confirme_par_user_id IS DISTINCT FROM OLD.confirme_par_user_id
        OR (OLD.au IS NOT NULL AND NEW.au IS DISTINCT FROM OLD.au)) THEN
        RAISE EXCEPTION 'un régime confirmé ne se réécrit pas : on le clôt et on en ouvre un autre' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END $$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_rh_regime_engagement_immuable ON public.ent_rh_regime_engagement;
CREATE TRIGGER ent_rh_regime_engagement_immuable BEFORE UPDATE OR DELETE ON public.ent_rh_regime_engagement
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_regime_engagement_immuable();

-- R-RH81 (garde de schéma) : aucune rémunération pour un agent dont tous les régimes en vigueur à la date d'effet sont sans paie.
-- Sans régime déclaré, la rémunération reste permise (le calcul de paie exige un régime confirmé : lot RH12c).
CREATE OR REPLACE FUNCTION public.ent_trg_rh_remuneration_garde_regime() RETURNS trigger AS $$
DECLARE
    v_agent UUID;
    v_regimes INT;
    v_paie INT;
BEGIN
    SELECT s.agent_id INTO v_agent
      FROM public.ent_rh_contrat c
      JOIN public.ent_rh_salarie s ON s.etablissement_id = c.etablissement_id AND s.id = c.salarie_id
     WHERE c.etablissement_id = NEW.etablissement_id AND c.id = NEW.contrat_id;
    SELECT count(*), count(*) FILTER (WHERE r.traitement = 'paie') INTO v_regimes, v_paie
      FROM public.ent_rh_regime_engagement r
      JOIN public.ent_agent_engagement e ON e.etablissement_id = r.etablissement_id AND e.id = r.engagement_id
     WHERE r.etablissement_id = NEW.etablissement_id AND e.agent_id = v_agent
       AND daterange(r.du, r.au, '[]') && daterange(NEW.du, NEW.au, '[]');
    IF v_regimes > 0 AND v_paie = 0 THEN
        RAISE EXCEPTION 'aucune rémunération pour un engagement dont le régime n''est pas la paie (R-RH81)' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END $$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_rh_remuneration_garde_regime ON public.ent_rh_remuneration;
CREATE TRIGGER ent_rh_remuneration_garde_regime BEFORE INSERT ON public.ent_rh_remuneration
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_remuneration_garde_regime();

ALTER TABLE public.ent_rh_journal DROP CONSTRAINT IF EXISTS ent_rh_journal_action_check;
ALTER TABLE public.ent_rh_journal ADD CONSTRAINT ent_rh_journal_action_check CHECK (action IN (
    'employeur_declare', 'salarie_enrole', 'nir_lu', 'iban_lu', 'iban_demande', 'iban_valide', 'iban_refuse',
    'pieces_parametrees', 'piece_deposee', 'piece_retiree', 'dossier_lu',
    'contrat_prepare', 'contrat_signe', 'contrat_annule', 'avenant_prepare', 'avenant_signe', 'remuneration_fixee',
    'remuneration_lue', 'essai_renouvele', 'contrat_termine', 'contrat_rompu', 'terme_modifie', 'fin_annoncee',
    'compteur_declare', 'compteur_mouvement', 'regime_defini',
    'regime_engagement_propose', 'regime_engagement_confirme', 'regime_engagement_change',
    -- Lots RH24 (3062) et RH25 (3063) : posés ici pour qu'une seule migration touche la contrainte.
    'payeur_declare', 'etat_prepare', 'etat_ligne_saisie', 'etat_arrete', 'etat_remis', 'etat_accuse', 'etat_rectifie',
    'etat_conteste', 'etat_conteste_traite', 'suivi_public_declare', 'suivi_public_maj', 'aesh_eleve_suivi'));

SELECT ent_rls_poser(ARRAY['ent_rh_regime_engagement']);
