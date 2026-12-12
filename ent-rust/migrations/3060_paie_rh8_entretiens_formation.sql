-- 3060 — Socle 49 (paie), lot RH8 : entretiens professionnels et formation (`docs/socles/49_PAIE.md` RR-14, RHP-211 à 222).
-- Entretien de parcours (dans l'année suivant l'embauche puis tous les 4 ans), bilan à 8 ans, entretien de retour d'absence longue,
-- entretien annuel facultatif ; compte rendu EN DEUX PARTIES, chacune signée par son auteur (jamais seul) ; demandes de formation,
-- décision ★, plan de développement des compétences, prise en charge OPCO, attestation. Aucune nature d'absence ici (R-RH6).
-- Aucune colonne JSON ni tableau (D-036). Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_rh_entretien (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    salarie_id UUID NOT NULL,
    type_entretien TEXT NOT NULL CHECK (type_entretien IN ('parcours', 'bilan_8_ans', 'retour_absence', 'annuel')),
    prevu_le DATE NOT NULL,
    tenu_le DATE,
    etat TEXT NOT NULL DEFAULT 'planifie' CHECK (etat IN ('planifie', 'tenu', 'clos', 'annule')),
    -- Retour d'absence longue : date de reprise (jamais la nature de l'absence).
    reprise_le DATE,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_entretien_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_entretien_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_entretien_tenu_chk CHECK ((etat IN ('tenu', 'clos')) = (tenu_le IS NOT NULL)),
    CONSTRAINT ent_rh_entretien_reprise_chk CHECK ((type_entretien = 'retour_absence') = (reprise_le IS NOT NULL))
);
-- Un seul entretien planifié d'un même type à la fois pour un salarié.
CREATE UNIQUE INDEX IF NOT EXISTS ent_rh_entretien_un_planifie_uq
    ON public.ent_rh_entretien (etablissement_id, salarie_id, type_entretien) WHERE etat = 'planifie';

CREATE TABLE IF NOT EXISTS public.ent_rh_entretien_partie (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entretien_id UUID NOT NULL,
    partie TEXT NOT NULL CHECK (partie IN ('employeur', 'salarie')),
    texte TEXT NOT NULL CHECK (char_length(texte) BETWEEN 1 AND 4000),
    redige_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    signe_le TIMESTAMPTZ,
    signe_par_user_id UUID REFERENCES public.ent_user (id),
    CONSTRAINT ent_rh_entretien_partie_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_entretien_partie_uq UNIQUE (etablissement_id, entretien_id, partie),
    CONSTRAINT ent_rh_entretien_partie_fk FOREIGN KEY (etablissement_id, entretien_id)
        REFERENCES public.ent_rh_entretien (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_entretien_partie_signature_chk CHECK ((signe_le IS NULL) = (signe_par_user_id IS NULL))
);

-- Une partie signée est figée ; un entretien ne se clôt que si les DEUX parties sont signées.
CREATE OR REPLACE FUNCTION public.ent_trg_rh_entretien_partie_figee() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF OLD.signe_le IS NOT NULL THEN
            RAISE EXCEPTION 'partie de compte rendu signée : suppression interdite';
        END IF;
        RETURN OLD;
    END IF;
    IF OLD.signe_le IS NOT NULL AND (NEW.texte IS DISTINCT FROM OLD.texte OR NEW.signe_le IS DISTINCT FROM OLD.signe_le
        OR NEW.signe_par_user_id IS DISTINCT FROM OLD.signe_par_user_id OR NEW.partie IS DISTINCT FROM OLD.partie) THEN
        RAISE EXCEPTION 'partie de compte rendu signée : contenu immuable';
    END IF;
    RETURN NEW;
END $$;
DROP TRIGGER IF EXISTS ent_trg_rh_entretien_partie_figee ON public.ent_rh_entretien_partie;
CREATE TRIGGER ent_trg_rh_entretien_partie_figee BEFORE UPDATE OR DELETE ON public.ent_rh_entretien_partie
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_entretien_partie_figee();

CREATE OR REPLACE FUNCTION public.ent_trg_rh_entretien_clos_signe() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF NEW.etat = 'clos' AND (SELECT count(*) FROM public.ent_rh_entretien_partie p
                               WHERE p.etablissement_id = NEW.etablissement_id AND p.entretien_id = NEW.id AND p.signe_le IS NOT NULL) <> 2 THEN
        RAISE EXCEPTION 'compte rendu : les deux parties doivent être signées avant la clôture';
    END IF;
    IF OLD.etat IN ('clos', 'annule') AND NEW.etat IS DISTINCT FROM OLD.etat THEN
        RAISE EXCEPTION 'entretien clos ou annulé : état définitif';
    END IF;
    RETURN NEW;
END $$;
DROP TRIGGER IF EXISTS ent_trg_rh_entretien_clos_signe ON public.ent_rh_entretien;
CREATE TRIGGER ent_trg_rh_entretien_clos_signe BEFORE UPDATE ON public.ent_rh_entretien
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_entretien_clos_signe();

CREATE TABLE IF NOT EXISTS public.ent_rh_formation_demande (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    salarie_id UUID NOT NULL,
    entretien_id UUID,
    origine TEXT NOT NULL CHECK (origine IN ('salarie', 'responsable', 'entretien')),
    intitule TEXT NOT NULL CHECK (char_length(intitule) BETWEEN 2 AND 120),
    organisme TEXT CHECK (organisme IS NULL OR char_length(organisme) BETWEEN 2 AND 120),
    heures INT NOT NULL CHECK (heures BETWEEN 1 AND 2000),
    cout_centimes BIGINT NOT NULL DEFAULT 0 CHECK (cout_centimes BETWEEN 0 AND 10000000),
    souhaitee_du DATE,
    annee_plan INT NOT NULL CHECK (annee_plan BETWEEN 2020 AND 2100),
    etat TEXT NOT NULL DEFAULT 'demandee' CHECK (etat IN ('demandee', 'acceptee', 'refusee', 'inscrite', 'realisee', 'annulee')),
    decide_par_user_id UUID REFERENCES public.ent_user (id),
    decide_le TIMESTAMPTZ,
    motif_refus TEXT CHECK (motif_refus IS NULL OR char_length(motif_refus) BETWEEN 3 AND 300),
    inscrit_du DATE,
    inscrit_au DATE,
    attestation_le DATE,
    opco_etat TEXT NOT NULL DEFAULT 'sans' CHECK (opco_etat IN ('sans', 'a_demander', 'demandee', 'accordee', 'refusee')),
    demande_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_formation_demande_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_formation_demande_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_formation_demande_entretien_fk FOREIGN KEY (etablissement_id, entretien_id)
        REFERENCES public.ent_rh_entretien (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_formation_demande_decision_chk CHECK (
        (etat IN ('demandee', 'annulee')) OR (decide_par_user_id IS NOT NULL AND decide_le IS NOT NULL)),
    CONSTRAINT ent_rh_formation_demande_refus_chk CHECK ((etat = 'refusee') = (motif_refus IS NOT NULL)),
    CONSTRAINT ent_rh_formation_demande_realisee_chk CHECK ((etat = 'realisee') = (attestation_le IS NOT NULL)),
    CONSTRAINT ent_rh_formation_demande_dates_chk CHECK (
        (inscrit_du IS NULL) = (inscrit_au IS NULL) AND (inscrit_du IS NULL OR inscrit_au >= inscrit_du)),
    CONSTRAINT ent_rh_formation_demande_inscrite_chk CHECK (etat NOT IN ('inscrite', 'realisee') OR inscrit_du IS NOT NULL)
);
CREATE INDEX IF NOT EXISTS ent_rh_formation_demande_salarie_idx ON public.ent_rh_formation_demande (etablissement_id, salarie_id);
CREATE INDEX IF NOT EXISTS ent_rh_formation_demande_plan_idx ON public.ent_rh_formation_demande (etablissement_id, annee_plan, etat);

-- Journal : liste COMPLÈTE des gestes (celle de 2983, plus RH8 et RH9).
ALTER TABLE public.ent_rh_journal DROP CONSTRAINT IF EXISTS ent_rh_journal_action_check;
ALTER TABLE public.ent_rh_journal ADD CONSTRAINT ent_rh_journal_action_check CHECK (action IN (
    'employeur_declare', 'salarie_enrole', 'nir_lu', 'iban_lu', 'iban_demande', 'iban_valide', 'iban_refuse',
    'pieces_parametrees', 'piece_deposee', 'piece_retiree', 'dossier_lu',
    'contrat_prepare', 'contrat_signe', 'contrat_annule', 'avenant_prepare', 'avenant_signe', 'remuneration_fixee',
    'remuneration_lue', 'essai_renouvele', 'contrat_termine', 'contrat_rompu', 'terme_modifie', 'fin_annoncee',
    'compteur_declare', 'compteur_mouvement', 'regime_defini',
    'regime_engagement_propose', 'regime_engagement_confirme', 'regime_engagement_change',
    'payeur_declare', 'etat_prepare', 'etat_ligne_saisie', 'etat_arrete', 'etat_remis', 'etat_accuse', 'etat_rectifie',
    'etat_conteste', 'etat_conteste_traite', 'suivi_public_declare', 'suivi_public_maj', 'aesh_eleve_suivi',
    'poste_ouvert', 'poste_ferme', 'candidat_recu', 'candidat_decide', 'candidats_purges', 'dpae_attestee',
    'titre_sejour_saisi', 'lien_embauche_cree', 'lien_embauche_utilise', 'registre_lu',
    -- Lot RH8.
    'entretien_planifie', 'entretien_tenu', 'entretien_partie_ecrite', 'entretien_partie_signee', 'entretien_clos',
    'entretien_annule', 'formation_demandee', 'formation_decidee', 'formation_inscrite', 'formation_realisee',
    'formation_opco', 'formation_annulee',
    -- Lot RH9.
    'remunerations_comparees'));

SELECT ent_rls_poser(ARRAY['ent_rh_entretien', 'ent_rh_entretien_partie', 'ent_rh_formation_demande']);
