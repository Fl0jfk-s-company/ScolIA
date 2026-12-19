-- 2993 — Socle 49 (paie), lot RH7 : santé et sécurité au travail, SANS donnée médicale (`docs/socles/49_PAIE.md` §14, RHP-200 à 210, R-RH6).
-- Visites et avis d'aptitude (apte / apte avec aménagements / inapte, jamais de motif), aménagements décrits de façon FONCTIONNELLE,
-- accidents du travail (date, lieu codé, déclarations ; aucune description médicale), DUERP versionné (conservation 40 ans),
-- actions de prévention, remise d'équipements de protection, contrôle des affichages obligatoires.
-- Aucune colonne JSON ni tableau (D-036). Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_rh_visite (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    salarie_id UUID NOT NULL,
    motif TEXT NOT NULL CHECK (motif IN ('embauche', 'periodique', 'reprise', 'pre_reprise', 'suivi_renforce')),
    etat TEXT NOT NULL DEFAULT 'a_demander' CHECK (etat IN ('a_demander', 'demandee', 'realisee', 'annulee')),
    demandee_le DATE,
    prevue_le DATE,
    realisee_le DATE,
    -- Conclusion du service de santé au travail : un code, jamais un diagnostic ni un motif (R-RH6).
    avis TEXT NOT NULL DEFAULT 'sans_avis' CHECK (avis IN ('apte', 'apte_amenagements', 'inapte', 'sans_avis')),
    avis_saisi_par_user_id UUID REFERENCES public.ent_user (id),
    avis_saisi_le TIMESTAMPTZ,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_visite_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_visite_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_visite_etat_chk CHECK (
        (etat <> 'a_demander' OR (demandee_le IS NULL AND realisee_le IS NULL))
        AND (etat <> 'demandee' OR (demandee_le IS NOT NULL AND realisee_le IS NULL))
        AND (etat <> 'realisee' OR realisee_le IS NOT NULL)),
    CONSTRAINT ent_rh_visite_avis_chk CHECK (
        (avis = 'sans_avis') = (avis_saisi_le IS NULL AND avis_saisi_par_user_id IS NULL)
        AND (avis = 'sans_avis' OR etat = 'realisee'))
);
CREATE INDEX IF NOT EXISTS ent_rh_visite_salarie_idx ON public.ent_rh_visite (etablissement_id, salarie_id, etat);

-- Aménagement de poste : description FONCTIONNELLE seulement (« pas de port de charges de plus de 5 kg »), jamais de cause médicale.
CREATE TABLE IF NOT EXISTS public.ent_rh_amenagement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    salarie_id UUID NOT NULL,
    visite_id UUID,
    description_fonctionnelle TEXT NOT NULL CHECK (char_length(btrim(description_fonctionnelle)) BETWEEN 3 AND 300),
    du DATE NOT NULL,
    au DATE,
    decide_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    decide_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_amenagement_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_amenagement_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_amenagement_visite_fk FOREIGN KEY (etablissement_id, visite_id)
        REFERENCES public.ent_rh_visite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_amenagement_dates_chk CHECK (au IS NULL OR au >= du)
);
CREATE INDEX IF NOT EXISTS ent_rh_amenagement_salarie_idx ON public.ent_rh_amenagement (etablissement_id, salarie_id, du);

-- Accident du travail : le fait (date, lieu codé), les déclarations et le signalement DSN. AUCUNE description médicale.
CREATE TABLE IF NOT EXISTS public.ent_rh_accident (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    salarie_id UUID NOT NULL,
    survenu_le DATE NOT NULL,
    lieu TEXT NOT NULL CHECK (lieu IN ('etablissement', 'trajet', 'mission', 'autre')),
    benin BOOLEAN NOT NULL DEFAULT false,
    arret_travail BOOLEAN NOT NULL DEFAULT false,
    -- Échéances de déclaration [NV] : 48 h ouvrables pour la déclaration à la caisse, 5 jours pour le signalement DSN.
    declaration_due_le DATE NOT NULL,
    declaree_le DATE,
    signalement_dsn_du_le DATE,
    signalement_dsn_fait_le DATE,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_accident_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_accident_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_accident_declaration_chk CHECK (declaration_due_le >= survenu_le AND (declaree_le IS NULL OR declaree_le >= survenu_le)),
    -- Un accident avec arrêt appelle un signalement DSN ; un accident bénin (registre) n'en appelle pas.
    CONSTRAINT ent_rh_accident_signalement_chk CHECK (
        (arret_travail AND NOT benin) = (signalement_dsn_du_le IS NOT NULL)
        AND (signalement_dsn_fait_le IS NULL OR signalement_dsn_du_le IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS ent_rh_accident_salarie_idx ON public.ent_rh_accident (etablissement_id, salarie_id, survenu_le);

-- DUERP : versions datées, ajout seul, conservées 40 ans (RR-13) ; le document vit au socle 7.
CREATE TABLE IF NOT EXISTS public.ent_rh_duerp_version (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    numero INT NOT NULL CHECK (numero >= 1),
    date_effet DATE NOT NULL,
    document_id UUID NOT NULL,
    cse_consulte_le DATE,
    conserve_jusqu_au DATE NOT NULL,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_duerp_version_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_duerp_version_numero_uq UNIQUE (etablissement_id, numero),
    CONSTRAINT ent_rh_duerp_version_document_fk FOREIGN KEY (etablissement_id, document_id)
        REFERENCES public.ent_doc_document (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_duerp_version_conservation_chk CHECK (conserve_jusqu_au >= date_effet + 14600)
);

CREATE OR REPLACE FUNCTION public.ent_trg_rh_duerp_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'DUERP : version conservée 40 ans, suppression interdite';
    END IF;
    -- Seule la date de consultation du CSE peut s'ajouter, une fois.
    IF OLD.cse_consulte_le IS NOT NULL
       OR NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.numero IS DISTINCT FROM OLD.numero OR NEW.date_effet IS DISTINCT FROM OLD.date_effet
       OR NEW.document_id IS DISTINCT FROM OLD.document_id OR NEW.conserve_jusqu_au IS DISTINCT FROM OLD.conserve_jusqu_au
       OR NEW.cree_par_user_id IS DISTINCT FROM OLD.cree_par_user_id OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'DUERP : version figée (seule la consultation du CSE s''ajoute, une fois)';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

DROP TRIGGER IF EXISTS ent_rh_duerp_garde ON public.ent_rh_duerp_version;
CREATE TRIGGER ent_rh_duerp_garde BEFORE UPDATE OR DELETE ON public.ent_rh_duerp_version
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_duerp_garde();

CREATE TABLE IF NOT EXISTS public.ent_rh_prevention_action (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    duerp_version_id UUID NOT NULL,
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 3 AND 200),
    echeance_le DATE,
    etat TEXT NOT NULL DEFAULT 'a_faire' CHECK (etat IN ('a_faire', 'en_cours', 'faite', 'abandonnee')),
    faite_le DATE,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_prevention_action_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_prevention_action_duerp_fk FOREIGN KEY (etablissement_id, duerp_version_id)
        REFERENCES public.ent_rh_duerp_version (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_prevention_action_faite_chk CHECK ((etat = 'faite') = (faite_le IS NOT NULL))
);

-- Remise d'équipements de protection individuelle (RHP-209) ; la restitution s'ajoute, la remise ne se réécrit pas.
CREATE TABLE IF NOT EXISTS public.ent_rh_epi_remise (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    salarie_id UUID NOT NULL,
    designation TEXT NOT NULL CHECK (char_length(btrim(designation)) BETWEEN 2 AND 120),
    remis_le DATE NOT NULL,
    restitue_le DATE,
    remis_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_epi_remise_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_epi_remise_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_epi_remise_dates_chk CHECK (restitue_le IS NULL OR restitue_le >= remis_le)
);

-- Contrôle des affichages et documents obligatoires (RHP-210) : un passage par contrôle, en ajout seul.
CREATE TABLE IF NOT EXISTS public.ent_rh_affichage_controle (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    code TEXT NOT NULL CHECK (code IN (
        'horaires', 'inspection_travail', 'sante_travail', 'harcelement', 'egalite', 'danger_consignes_incendie',
        'convention_collective', 'reglement_interieur', 'secours_urgence')),
    verifie_le DATE NOT NULL,
    conforme BOOLEAN NOT NULL,
    note TEXT CHECK (note IS NULL OR char_length(btrim(note)) BETWEEN 3 AND 200),
    verifie_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_affichage_controle_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_affichage_controle_note_chk CHECK (conforme OR note IS NOT NULL)
);
CREATE INDEX IF NOT EXISTS ent_rh_affichage_controle_idx ON public.ent_rh_affichage_controle (etablissement_id, code, verifie_le);

DROP TRIGGER IF EXISTS ent_rh_affichage_controle_ajout_seul ON public.ent_rh_affichage_controle;
CREATE TRIGGER ent_rh_affichage_controle_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_rh_affichage_controle
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul();
DROP TRIGGER IF EXISTS ent_rh_affichage_controle_sans_truncate ON public.ent_rh_affichage_controle;
CREATE TRIGGER ent_rh_affichage_controle_sans_truncate BEFORE TRUNCATE ON public.ent_rh_affichage_controle
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_rh_visite', 'ent_rh_amenagement', 'ent_rh_accident', 'ent_rh_duerp_version',
    'ent_rh_prevention_action', 'ent_rh_epi_remise', 'ent_rh_affichage_controle']);
