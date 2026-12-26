-- 7484 — Socle 44, lot RM7 : sécurité des locaux (conception 44 §13). Registre de sécurité d'un ERP (CCH R143-44) : travaux,
-- personnel de sécurité, consignes, vérifications périodiques et échéances, visites de la commission, prescriptions et leur
-- levée, exercices ; registre des dangers graves et imminents. Rien ne se supprime : vérifications et visites sont en ajout
-- seul, une écriture du registre s'annule avec un motif. Additive et rejouable. RLS posée.

CREATE TABLE IF NOT EXISTS public.ent_materiel_securite_reglage (
    etablissement_id UUID PRIMARY KEY CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    categorie_erp SMALLINT CHECK (categorie_erp BETWEEN 1 AND 5),
    hebergement BOOLEAN NOT NULL DEFAULT false,
    commission_mois INTEGER CHECK (commission_mois BETWEEN 6 AND 120),
    exercices_par_an INTEGER NOT NULL DEFAULT 3 CHECK (exercices_par_an BETWEEN 2 AND 12),
    rappel_jours INTEGER NOT NULL DEFAULT 30 CHECK (rappel_jours BETWEEN 7 AND 180),
    modifie_par_user_id UUID NOT NULL,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS public.ent_materiel_securite_controle (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    type_controle TEXT NOT NULL CHECK (type_controle IN ('extincteurs', 'alarme_ssi', 'ssi_triennale', 'desenfumage',
        'electricite', 'eclairage_securite', 'gaz', 'chauffage_ventilation', 'cuisson_hottes', 'ascenseur',
        'portes_automatiques', 'equipements_sportifs', 'aires_jeux', 'vehicule', 'autre')),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 160),
    batiment_id UUID,
    periodicite_mois INTEGER NOT NULL CHECK (periodicite_mois BETWEEN 1 AND 120),
    organisme_requis BOOLEAN NOT NULL,
    commandee_par TEXT NOT NULL CHECK (commandee_par IN ('etablissement', 'collectivite', 'organisme_gestion')),
    derniere_le DATE,
    prochaine_le DATE NOT NULL,
    suivi TEXT CHECK (suivi IS NULL OR char_length(suivi) <= 500),
    suivi_le DATE,
    actif BOOLEAN NOT NULL DEFAULT true,
    version INTEGER NOT NULL DEFAULT 1,
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_materiel_securite_controle_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_materiel_securite_controle_batiment_fk FOREIGN KEY (etablissement_id, batiment_id)
        REFERENCES public.ent_batiment (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_materiel_securite_controle_echeance_idx
    ON public.ent_materiel_securite_controle (etablissement_id, prochaine_le) WHERE actif;

CREATE TABLE IF NOT EXISTS public.ent_materiel_securite_verification (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    controle_id UUID NOT NULL,
    realisee_le DATE NOT NULL,
    organisme TEXT CHECK (organisme IS NULL OR char_length(organisme) <= 160),
    resultat TEXT NOT NULL CHECK (resultat IN ('conforme', 'observations', 'non_conforme')),
    rapport_ref TEXT CHECK (rapport_ref IS NULL OR char_length(rapport_ref) <= 200),
    prochaine_le DATE NOT NULL,
    saisie_par_user_id UUID NOT NULL,
    saisie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_materiel_securite_verification_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_materiel_securite_verification_controle_fk FOREIGN KEY (etablissement_id, controle_id)
        REFERENCES public.ent_materiel_securite_controle (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_materiel_securite_commission (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    passee_le DATE NOT NULL,
    type_visite TEXT NOT NULL CHECK (type_visite IN ('periodique', 'inopinee', 'reception')),
    avis TEXT NOT NULL CHECK (avis IN ('favorable', 'defavorable')),
    pv_ref TEXT CHECK (pv_ref IS NULL OR char_length(pv_ref) <= 200),
    saisie_par_user_id UUID NOT NULL,
    saisie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_materiel_securite_commission_id_uq UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_materiel_securite_prescription (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    verification_id UUID,
    commission_id UUID,
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 500),
    responsable_user_id UUID NOT NULL,
    echeance DATE NOT NULL,
    levee_le DATE,
    levee_par_user_id UUID,
    justificatif TEXT CHECK (justificatif IS NULL OR char_length(justificatif) <= 500),
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_materiel_securite_prescription_source_chk CHECK (verification_id IS NULL OR commission_id IS NULL),
    CONSTRAINT ent_materiel_securite_prescription_levee_chk
        CHECK ((levee_le IS NULL) = (levee_par_user_id IS NULL) AND (levee_le IS NULL) = (justificatif IS NULL)),
    CONSTRAINT ent_materiel_securite_prescription_verification_fk FOREIGN KEY (etablissement_id, verification_id)
        REFERENCES public.ent_materiel_securite_verification (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_materiel_securite_prescription_commission_fk FOREIGN KEY (etablissement_id, commission_id)
        REFERENCES public.ent_materiel_securite_commission (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_materiel_securite_prescription_ouverte_idx
    ON public.ent_materiel_securite_prescription (etablissement_id, echeance) WHERE levee_le IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_materiel_securite_registre (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    rubrique TEXT NOT NULL CHECK (rubrique IN ('travaux', 'personnel_securite', 'consignes', 'exercice')),
    date_fait DATE NOT NULL,
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 200),
    detail TEXT CHECK (detail IS NULL OR char_length(detail) <= 2000),
    entreprise TEXT CHECK (entreprise IS NULL OR char_length(entreprise) <= 200),
    saisi_par_user_id UUID NOT NULL,
    saisi_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    annule_le TIMESTAMPTZ,
    annule_par_user_id UUID,
    motif_annulation TEXT CHECK (motif_annulation IS NULL OR char_length(motif_annulation) <= 300),
    CONSTRAINT ent_materiel_securite_registre_annulation_chk
        CHECK ((annule_le IS NULL) = (annule_par_user_id IS NULL) AND (annule_le IS NULL) = (motif_annulation IS NULL))
);
CREATE INDEX IF NOT EXISTS ent_materiel_securite_registre_idx
    ON public.ent_materiel_securite_registre (etablissement_id, rubrique, date_fait);

CREATE TABLE IF NOT EXISTS public.ent_materiel_securite_dgi (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    numero INTEGER NOT NULL,
    signale_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    lieu TEXT NOT NULL CHECK (char_length(btrim(lieu)) BETWEEN 1 AND 160),
    description TEXT NOT NULL CHECK (char_length(btrim(description)) BETWEEN 1 AND 1000),
    signale_par_user_id UUID NOT NULL,
    mesures TEXT CHECK (mesures IS NULL OR char_length(mesures) <= 2000),
    clos_le TIMESTAMPTZ,
    clos_par_user_id UUID,
    CONSTRAINT ent_materiel_securite_dgi_numero_uq UNIQUE (etablissement_id, numero),
    CONSTRAINT ent_materiel_securite_dgi_clos_chk CHECK ((clos_le IS NULL) = (clos_par_user_id IS NULL))
);

DROP TRIGGER IF EXISTS ent_materiel_securite_verification_immuable ON public.ent_materiel_securite_verification;
CREATE TRIGGER ent_materiel_securite_verification_immuable BEFORE UPDATE OR DELETE ON public.ent_materiel_securite_verification
    FOR EACH ROW EXECUTE FUNCTION public.ent_sortie_ajout_seul();
DROP TRIGGER IF EXISTS ent_materiel_securite_commission_immuable ON public.ent_materiel_securite_commission;
CREATE TRIGGER ent_materiel_securite_commission_immuable BEFORE UPDATE OR DELETE ON public.ent_materiel_securite_commission
    FOR EACH ROW EXECUTE FUNCTION public.ent_sortie_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_materiel_securite_reglage', 'ent_materiel_securite_controle',
    'ent_materiel_securite_verification', 'ent_materiel_securite_commission', 'ent_materiel_securite_prescription',
    'ent_materiel_securite_registre', 'ent_materiel_securite_dgi']);
