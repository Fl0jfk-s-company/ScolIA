-- 6451 — Socle 43, lots P0 et T0 : activités périscolaires et transports (`docs/socles/43_PERISCOLAIRE_TRANSPORTS.md`).
--
-- Activités (places, liste d'attente, autorisation d'un responsable, séances, présence provisoire, lignes à facturer)
-- et transports (lignes, arrêts, abonnements). Les faits (inscriptions, séances, présences, abonnements) ne se
-- suppriment jamais : on clôt. Additive et rejouable ; fonction à `search_path` fixé ; RLS par `ent_rls_poser`.

CREATE TABLE IF NOT EXISTS public.ent_per_activite (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    code TEXT NOT NULL CHECK (code ~ '^[a-z0-9_]{1,40}$'),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 100),
    nature TEXT NOT NULL CHECK (nature IN ('club', 'association_sportive', 'etude', 'garderie', 'atelier', 'accompagnement', 'autre')),
    site_id UUID,
    responsable_agent_id UUID,
    -- NULL = places illimitées.
    places SMALLINT CHECK (places IS NULL OR places BETWEEN 1 AND 500),
    jours SMALLINT[] NOT NULL CHECK (cardinality(jours) BETWEEN 1 AND 7 AND jours <@ ARRAY[1, 2, 3, 4, 5, 6, 7]::SMALLINT[]),
    heure_debut TIME NOT NULL,
    heure_fin TIME NOT NULL,
    du DATE NOT NULL,
    au DATE NOT NULL,
    -- Tarif informatif par période (centimes) ; le socle 24 facture, ce socle ne calcule rien.
    tarif_centimes INTEGER CHECK (tarif_centimes IS NULL OR tarif_centimes BETWEEN 0 AND 1000000),
    etat TEXT NOT NULL DEFAULT 'brouillon' CHECK (etat IN ('brouillon', 'ouverte', 'close', 'annulee')),
    cree_par UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_per_activite_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_per_activite_code_uq UNIQUE (etablissement_id, code),
    CONSTRAINT ent_per_activite_heures_chk CHECK (heure_fin > heure_debut),
    CONSTRAINT ent_per_activite_dates_chk CHECK (au >= du),
    CONSTRAINT ent_per_activite_agent_fk FOREIGN KEY (etablissement_id, responsable_agent_id)
        REFERENCES public.ent_agent (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_per_inscription (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    activite_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    etat TEXT NOT NULL CHECK (etat IN ('inscrit', 'attente', 'attente_autorisation', 'retire')),
    -- Ordre d'arrivée sur la liste d'attente (NULL hors liste).
    rang_attente INTEGER,
    -- Autorisation d'un responsable légal (R-PS3) ; NULL = non reçue.
    autorisee_le DATE,
    autorisation_source TEXT CHECK (autorisation_source IS NULL OR autorisation_source IN ('famille', 'secretariat', 'majeur', 'direction')),
    retire_motif TEXT CHECK (retire_motif IS NULL OR retire_motif IN ('famille', 'eleve', 'etablissement', 'fin_activite', 'autre')),
    demande_par UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_le TIMESTAMPTZ,
    CONSTRAINT ent_per_inscription_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_per_inscription_activite_fk FOREIGN KEY (etablissement_id, activite_id)
        REFERENCES public.ent_per_activite (etablissement_id, id),
    CONSTRAINT ent_per_inscription_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id),
    CONSTRAINT ent_per_inscription_retrait_chk CHECK ((etat = 'retire') = (retire_le IS NOT NULL AND retire_motif IS NOT NULL)),
    CONSTRAINT ent_per_inscription_rang_chk CHECK ((etat = 'attente') = (rang_attente IS NOT NULL))
);
-- Une seule inscription en cours par activité et par élève.
CREATE UNIQUE INDEX IF NOT EXISTS ent_per_inscription_en_cours_uq
    ON public.ent_per_inscription (etablissement_id, activite_id, eleve_id) WHERE etat <> 'retire';
CREATE INDEX IF NOT EXISTS ent_per_inscription_eleve_idx ON public.ent_per_inscription (etablissement_id, eleve_id);

CREATE TABLE IF NOT EXISTS public.ent_per_seance (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    activite_id UUID NOT NULL,
    jour DATE NOT NULL,
    etat TEXT NOT NULL DEFAULT 'prevue' CHECK (etat IN ('prevue', 'tenue', 'annulee')),
    annulation_motif TEXT CHECK (annulation_motif IS NULL OR annulation_motif IN ('absence_animateur', 'fermeture', 'meteo', 'effectif', 'autre')),
    appel_par UUID,
    appel_le TIMESTAMPTZ,
    CONSTRAINT ent_per_seance_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_per_seance_jour_uq UNIQUE (etablissement_id, activite_id, jour),
    CONSTRAINT ent_per_seance_activite_fk FOREIGN KEY (etablissement_id, activite_id)
        REFERENCES public.ent_per_activite (etablissement_id, id),
    CONSTRAINT ent_per_seance_etat_chk CHECK ((etat = 'annulee') = (annulation_motif IS NOT NULL)),
    CONSTRAINT ent_per_seance_appel_chk CHECK ((etat = 'tenue') = (appel_le IS NOT NULL))
);

CREATE TABLE IF NOT EXISTS public.ent_per_presence (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    seance_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    statut TEXT NOT NULL CHECK (statut IN ('present', 'absent', 'excuse')),
    saisi_par UUID NOT NULL,
    saisi_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_per_presence_uq UNIQUE (etablissement_id, seance_id, eleve_id),
    CONSTRAINT ent_per_presence_seance_fk FOREIGN KEY (etablissement_id, seance_id)
        REFERENCES public.ent_per_seance (etablissement_id, id),
    CONSTRAINT ent_per_presence_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id)
);

-- Lignes à facturer lues par le socle 24 ; annulées (jamais supprimées) si l'inscription est retirée avant consommation.
CREATE TABLE IF NOT EXISTS public.ent_per_a_facturer (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    inscription_id UUID NOT NULL,
    activite_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    montant_centimes INTEGER NOT NULL CHECK (montant_centimes >= 0),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    consomme_le TIMESTAMPTZ,
    annule_le TIMESTAMPTZ,
    CONSTRAINT ent_per_a_facturer_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_per_a_facturer_inscription_fk FOREIGN KEY (etablissement_id, inscription_id)
        REFERENCES public.ent_per_inscription (etablissement_id, id),
    CONSTRAINT ent_per_a_facturer_etat_chk CHECK (consomme_le IS NULL OR annule_le IS NULL)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_per_a_facturer_inscription_uq
    ON public.ent_per_a_facturer (etablissement_id, inscription_id) WHERE annule_le IS NULL;

-- Transports ------------------------------------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS public.ent_transport_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    code TEXT NOT NULL CHECK (code ~ '^[a-z0-9_]{1,40}$'),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 100),
    organisateur TEXT NOT NULL CHECK (organisateur IN ('region', 'departement', 'commune', 'etablissement', 'autre')),
    ferme_le DATE,
    cree_par UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_transport_ligne_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_transport_ligne_code_uq UNIQUE (etablissement_id, code)
);

CREATE TABLE IF NOT EXISTS public.ent_transport_arret (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    ligne_id UUID NOT NULL,
    ordre SMALLINT NOT NULL CHECK (ordre BETWEEN 1 AND 200),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 100),
    heure_matin TIME,
    heure_soir TIME,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_transport_arret_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_transport_arret_ordre_uq UNIQUE (etablissement_id, ligne_id, ordre),
    CONSTRAINT ent_transport_arret_ligne_fk FOREIGN KEY (etablissement_id, ligne_id)
        REFERENCES public.ent_transport_ligne (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_transport_abonnement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    ligne_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    arret_montee_id UUID NOT NULL,
    arret_descente_id UUID NOT NULL,
    -- Jours ISO ; défaut lundi à vendredi.
    jours SMALLINT[] NOT NULL DEFAULT ARRAY[1, 2, 3, 4, 5]::SMALLINT[]
        CHECK (cardinality(jours) BETWEEN 1 AND 7 AND jours <@ ARRAY[1, 2, 3, 4, 5, 6, 7]::SMALLINT[]),
    du DATE NOT NULL,
    au DATE,
    source TEXT NOT NULL DEFAULT 'saisie' CHECK (source IN ('saisie', 'import')),
    clos_le TIMESTAMPTZ,
    cree_par UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_transport_abonnement_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_transport_abonnement_dates_chk CHECK (au IS NULL OR au >= du),
    CONSTRAINT ent_transport_abonnement_arrets_chk CHECK (arret_montee_id <> arret_descente_id),
    CONSTRAINT ent_transport_abonnement_ligne_fk FOREIGN KEY (etablissement_id, ligne_id)
        REFERENCES public.ent_transport_ligne (etablissement_id, id),
    CONSTRAINT ent_transport_abonnement_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id),
    CONSTRAINT ent_transport_abonnement_montee_fk FOREIGN KEY (etablissement_id, arret_montee_id)
        REFERENCES public.ent_transport_arret (etablissement_id, id),
    CONSTRAINT ent_transport_abonnement_descente_fk FOREIGN KEY (etablissement_id, arret_descente_id)
        REFERENCES public.ent_transport_arret (etablissement_id, id)
);
-- R-PS9 : pas deux abonnements actifs de même élève et de même ligne sur des périodes qui se recouvrent.
CREATE EXTENSION IF NOT EXISTS btree_gist;
DO $$ BEGIN
    ALTER TABLE public.ent_transport_abonnement ADD CONSTRAINT ent_transport_abonnement_sans_chevauchement
        EXCLUDE USING gist (etablissement_id WITH =, ligne_id WITH =, eleve_id WITH =,
                            daterange(du, au, '[]') WITH &&) WHERE (clos_le IS NULL);
EXCEPTION WHEN duplicate_object OR duplicate_table THEN NULL; END $$;

-- Gardes : les faits ne se suppriment pas ; contenu figé là où l'historique l'exige.
CREATE OR REPLACE FUNCTION public.ent_per_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION '%: aucune suppression (historique conservé)', TG_TABLE_NAME USING ERRCODE = '23514';
    END IF;
    IF TG_TABLE_NAME = 'ent_per_inscription' AND TG_OP = 'UPDATE' THEN
        IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
           OR NEW.activite_id IS DISTINCT FROM OLD.activite_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id THEN
            RAISE EXCEPTION 'ent_per_inscription : activité et élève ne changent pas' USING ERRCODE = '23514';
        END IF;
        IF OLD.etat = 'retire' THEN
            RAISE EXCEPTION 'ent_per_inscription : une inscription retirée ne se rouvre pas (en créer une autre)' USING ERRCODE = '23514';
        END IF;
    ELSIF TG_TABLE_NAME = 'ent_per_seance' AND TG_OP = 'UPDATE' THEN
        IF NEW.id IS DISTINCT FROM OLD.id OR NEW.activite_id IS DISTINCT FROM OLD.activite_id OR NEW.jour IS DISTINCT FROM OLD.jour THEN
            RAISE EXCEPTION 'ent_per_seance : activité et jour ne changent pas' USING ERRCODE = '23514';
        END IF;
        IF OLD.etat = 'annulee' THEN
            RAISE EXCEPTION 'ent_per_seance : une séance annulée ne se rouvre pas' USING ERRCODE = '23514';
        END IF;
    ELSIF TG_TABLE_NAME = 'ent_transport_abonnement' AND TG_OP = 'UPDATE' THEN
        IF NEW.id IS DISTINCT FROM OLD.id OR NEW.ligne_id IS DISTINCT FROM OLD.ligne_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id
           OR NEW.arret_montee_id IS DISTINCT FROM OLD.arret_montee_id OR NEW.arret_descente_id IS DISTINCT FROM OLD.arret_descente_id
           OR NEW.du IS DISTINCT FROM OLD.du OR NEW.source IS DISTINCT FROM OLD.source THEN
            RAISE EXCEPTION 'ent_transport_abonnement : seule la fin ou la clôture change' USING ERRCODE = '23514';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_per_inscription_garde_trg ON public.ent_per_inscription;
CREATE TRIGGER ent_per_inscription_garde_trg BEFORE UPDATE OR DELETE ON public.ent_per_inscription FOR EACH ROW EXECUTE FUNCTION public.ent_per_garde();
DROP TRIGGER IF EXISTS ent_per_seance_garde_trg ON public.ent_per_seance;
CREATE TRIGGER ent_per_seance_garde_trg BEFORE UPDATE OR DELETE ON public.ent_per_seance FOR EACH ROW EXECUTE FUNCTION public.ent_per_garde();
DROP TRIGGER IF EXISTS ent_per_presence_garde_trg ON public.ent_per_presence;
CREATE TRIGGER ent_per_presence_garde_trg BEFORE DELETE ON public.ent_per_presence FOR EACH ROW EXECUTE FUNCTION public.ent_per_garde();
DROP TRIGGER IF EXISTS ent_transport_abonnement_garde_trg ON public.ent_transport_abonnement;
CREATE TRIGGER ent_transport_abonnement_garde_trg BEFORE UPDATE OR DELETE ON public.ent_transport_abonnement FOR EACH ROW EXECUTE FUNCTION public.ent_per_garde();
DROP TRIGGER IF EXISTS ent_per_activite_garde_trg ON public.ent_per_activite;
CREATE TRIGGER ent_per_activite_garde_trg BEFORE DELETE ON public.ent_per_activite FOR EACH ROW EXECUTE FUNCTION public.ent_per_garde();

SELECT public.ent_rls_poser(ARRAY[
    'ent_per_activite', 'ent_per_inscription', 'ent_per_seance', 'ent_per_presence', 'ent_per_a_facturer',
    'ent_transport_ligne', 'ent_transport_arret', 'ent_transport_abonnement']);
