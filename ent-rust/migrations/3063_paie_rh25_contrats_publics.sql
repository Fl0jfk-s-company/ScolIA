-- 3063 — Socle 49 (paie), lot RH25 : contrats de l'EPLE (AED, AESH, PEC, vacataires) (`docs/socles/49_PAIE.md` §36.3 PU-3 à PU-7,
-- §36.10 ; RHP-350 à 356). Suivi d'un engagement de droit public ou aidé : autorisation du CA, procès-verbal d'installation,
-- service annuel de référence (1 607 h), crédit de formation, cap légal de six ans, tuteur et bilan d'un PEC, suivi AESH par
-- élève SANS donnée médicale. Aucune rémunération ici (R-RH81). Aucune colonne JSON ni tableau (D-036). Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_rh_contrat_public_suivi (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    engagement_id UUID NOT NULL,
    cadre TEXT NOT NULL CHECK (cadre IN ('aed', 'aesh', 'pec', 'vacation')),
    -- Délibération du conseil d'administration qui autorise le recrutement (socle des instances : référence saisie).
    autorisation_ca_ref TEXT CHECK (autorisation_ca_ref IS NULL OR autorisation_ca_ref ~ '^[A-Za-z0-9][A-Za-z0-9 ._/-]{1,59}$'),
    autorisation_ca_le DATE,
    pv_installation_objet_id UUID,
    pv_installation_le DATE,
    -- Service annuel de référence en heures (1 607 h pour un AED à temps plein) et crédit d'heures de formation.
    heures_annuelles_ref INT NOT NULL DEFAULT 1607 CHECK (heures_annuelles_ref BETWEEN 1 AND 3000),
    credit_formation_heures INT CHECK (credit_formation_heures IS NULL OR credit_formation_heures BETWEEN 0 AND 1607),
    -- Premier recrutement dans le cadre et services antérieurs comptant pour le cap de six ans.
    debut_cumul_le DATE NOT NULL,
    anciennete_anterieure_jours INT NOT NULL DEFAULT 0 CHECK (anciennete_anterieure_jours BETWEEN 0 AND 4000),
    cap_legal_le DATE,
    cdi_propose_le DATE,
    -- PEC : tuteur (agent) et bilan de sortie.
    tuteur_agent_id UUID,
    bilan_sortie_le DATE,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_contrat_public_suivi_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_contrat_public_suivi_engagement_uq UNIQUE (etablissement_id, engagement_id),
    CONSTRAINT ent_rh_contrat_public_suivi_engagement_fk FOREIGN KEY (etablissement_id, engagement_id)
        REFERENCES public.ent_agent_engagement (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_contrat_public_suivi_tuteur_fk FOREIGN KEY (etablissement_id, tuteur_agent_id)
        REFERENCES public.ent_agent (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_contrat_public_suivi_ca_chk CHECK ((autorisation_ca_ref IS NULL) = (autorisation_ca_le IS NULL)),
    CONSTRAINT ent_rh_contrat_public_suivi_pec_chk CHECK (cadre = 'pec' OR (tuteur_agent_id IS NULL AND bilan_sortie_le IS NULL)),
    CONSTRAINT ent_rh_contrat_public_suivi_cdi_chk CHECK (cdi_propose_le IS NULL OR cadre IN ('aed', 'aesh'))
);

-- Suivi d'un AESH par élève accompagné : heures et période, jamais de donnée médicale ni de motif de notification.
CREATE TABLE IF NOT EXISTS public.ent_rh_aesh_eleve (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    suivi_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    du DATE NOT NULL,
    au DATE,
    heures_hebdo_minutes INT NOT NULL CHECK (heures_hebdo_minutes BETWEEN 1 AND 3000),
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_aesh_eleve_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_aesh_eleve_dates_chk CHECK (au IS NULL OR au >= du),
    CONSTRAINT ent_rh_aesh_eleve_suivi_fk FOREIGN KEY (etablissement_id, suivi_id)
        REFERENCES public.ent_rh_contrat_public_suivi (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_aesh_eleve_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
DO $$ BEGIN
    ALTER TABLE public.ent_rh_aesh_eleve ADD CONSTRAINT ent_rh_aesh_eleve_pas_de_chevauchement
        EXCLUDE USING gist (etablissement_id WITH =, suivi_id WITH =, eleve_id WITH =, daterange(du, au, '[]') WITH &&);
EXCEPTION WHEN duplicate_object OR duplicate_table THEN NULL; END $$;

SELECT ent_rls_poser(ARRAY['ent_rh_contrat_public_suivi', 'ent_rh_aesh_eleve']);
