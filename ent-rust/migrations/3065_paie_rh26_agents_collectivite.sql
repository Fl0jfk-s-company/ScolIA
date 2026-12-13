-- 3065 — Socle 49 (paie), lot RH26 : agents de la collectivité (`docs/socles/49_PAIE.md` RHP-357 à 359). Aucune paie (R-RH81).
-- Habilitations, équipements de protection individuelle (EPI) remis, accidents de service. AUCUNE donnée de santé : un accident ne
-- porte ni description, ni lésion, ni arrêt ; seulement le fait, sa catégorie et la date de transmission à la collectivité.
-- Les absences et congés viennent du socle 15 (états RH24) ; l'export mensuel reprend l'état arrêté. Aucune colonne JSON (D-036).

CREATE TABLE IF NOT EXISTS public.ent_rh_habilitation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    agent_id UUID NOT NULL,
    type_habilitation TEXT NOT NULL CHECK (type_habilitation IN
        ('electrique', 'caces', 'sst', 'incendie', 'hygiene_alimentaire', 'travail_en_hauteur', 'produits_chimiques', 'autre')),
    obtenue_le DATE NOT NULL,
    valide_jusqu_au DATE,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_habilitation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_habilitation_agent_fk FOREIGN KEY (etablissement_id, agent_id)
        REFERENCES public.ent_agent (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_habilitation_dates_chk CHECK (valide_jusqu_au IS NULL OR valide_jusqu_au >= obtenue_le)
);
CREATE INDEX IF NOT EXISTS ent_rh_habilitation_agent_idx ON public.ent_rh_habilitation (etablissement_id, agent_id);

CREATE TABLE IF NOT EXISTS public.ent_rh_epi_agent (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    agent_id UUID NOT NULL,
    categorie TEXT NOT NULL CHECK (categorie IN
        ('chaussures', 'gants', 'casque', 'vetement', 'protection_auditive', 'lunettes', 'masque', 'autre')),
    remis_le DATE NOT NULL,
    a_renouveler_le DATE,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_epi_agent_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_epi_agent_agent_fk FOREIGN KEY (etablissement_id, agent_id)
        REFERENCES public.ent_agent (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_epi_agent_dates_chk CHECK (a_renouveler_le IS NULL OR a_renouveler_le >= remis_le)
);
CREATE INDEX IF NOT EXISTS ent_rh_epi_agent_agent_idx ON public.ent_rh_epi_agent (etablissement_id, agent_id);

CREATE TABLE IF NOT EXISTS public.ent_rh_accident_service (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    agent_id UUID NOT NULL,
    survenu_le DATE NOT NULL,
    lieu TEXT NOT NULL CHECK (lieu IN ('etablissement', 'trajet', 'exterieur')),
    categorie TEXT NOT NULL CHECK (categorie IN ('chute', 'manutention', 'outil', 'circulation', 'produit', 'autre')),
    transmis_collectivite_le DATE,
    declare_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    declare_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_accident_service_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_accident_service_agent_fk FOREIGN KEY (etablissement_id, agent_id)
        REFERENCES public.ent_agent (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_accident_service_transmis_chk CHECK (transmis_collectivite_le IS NULL OR transmis_collectivite_le >= survenu_le)
);
CREATE INDEX IF NOT EXISTS ent_rh_accident_service_agent_idx ON public.ent_rh_accident_service (etablissement_id, agent_id);

-- Journal : liste COMPLÈTE des gestes (celle de 3060, plus RH26).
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
    'entretien_planifie', 'entretien_tenu', 'entretien_partie_ecrite', 'entretien_partie_signee', 'entretien_clos',
    'entretien_annule', 'formation_demandee', 'formation_decidee', 'formation_inscrite', 'formation_realisee',
    'formation_opco', 'formation_annulee', 'remunerations_comparees',
    -- Gestes des lots RH3b et RH4 (2987 à 2989) : cette liste est la dernière à remplacer la contrainte, elle doit les contenir.
    'regle_acquisition_definie', 'acquisition_mensuelle', 'conge_decompte', 'conge_recredite', 'heure_demandee', 'heure_validee',
    'heure_refusee', 'heure_annulee', 'heure_attestee', 'regularisation_proposee', 'regularisation_appliquee', 'regularisation_refusee',
    'periode_ouverte', 'variables_importees', 'variable_validee', 'variable_annulee', 'decision_prise', 'variable_posee',
    'contestation_ouverte', 'contestation_repondue', 'anomalie_motivee', 'periode_arretee', 'periode_rouverte',
    -- Lot RH26.
    'habilitation_declaree', 'epi_remis', 'accident_service_declare', 'accident_service_transmis', 'export_collectivite_lu'));

SELECT ent_rls_poser(ARRAY['ent_rh_habilitation', 'ent_rh_epi_agent', 'ent_rh_accident_service']);
