-- 2385 — Socle 19, lot AG5 (première tranche) : campagnes de rendez-vous (rencontres parents-professeurs,
-- entretiens). Réf. : 19_AGENDA_RDV.md §11, §19.5 (AGD-192 à AGD-206), R-AG4, R-AG12, R-AG24, R-AG29, R-AG31.
--
-- * Une campagne porte des HÔTES et, pour chacun, des CRÉNEAUX générés (durée fixe, pauses). Réserver un créneau
--   crée un rendez-vous CONFIRMÉ (`ent_agenda_rdv`, migration 2384) : le moteur de rendez-vous reste unique.
-- * Un créneau est libre tant qu'aucun rendez-vous actif n'y est rattaché : un rendez-vous annulé, refusé ou
--   « à revoir » libère le créneau sans autre écriture.
-- * Deux créneaux du même hôte ne se chevauchent jamais (EXCLUDE USING gist).
-- * Rejouable.

CREATE TABLE IF NOT EXISTS ent_agenda_campagne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    nom TEXT NOT NULL CHECK (length(btrim(nom)) BETWEEN 1 AND 120),
    nature TEXT NOT NULL DEFAULT 'scolaire' CHECK (nature IN ('scolaire', 'orientation', 'direction')),
    statut TEXT NOT NULL DEFAULT 'brouillon' CHECK (statut IN ('brouillon', 'ouverte', 'suspendue', 'close')),
    duree_min SMALLINT NOT NULL DEFAULT 10 CHECK (duree_min BETWEEN 5 AND 60),
    -- Fenêtre de réservation ; NULL = pas de borne.
    ouverture_le TIMESTAMPTZ,
    fermeture_le TIMESTAMPTZ,
    plafond_par_famille SMALLINT NOT NULL DEFAULT 12 CHECK (plafond_par_famille BETWEEN 1 AND 30),
    un_par_hote BOOLEAN NOT NULL DEFAULT true,
    cree_par_user_id UUID NOT NULL,
    version INTEGER NOT NULL DEFAULT 1 CHECK (version > 0),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_agenda_campagne_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_agenda_campagne_fenetre_chk CHECK (
        ouverture_le IS NULL OR fermeture_le IS NULL OR fermeture_le > ouverture_le)
);

CREATE TABLE IF NOT EXISTS ent_agenda_campagne_hote (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    user_id UUID NOT NULL,
    salle_id UUID,
    modalite TEXT NOT NULL DEFAULT 'sur_place' CHECK (modalite IN ('sur_place', 'telephone', 'visio')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_agenda_campagne_hote_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_agenda_campagne_hote_uq UNIQUE (etablissement_id, campagne_id, user_id),
    CONSTRAINT ent_agenda_campagne_hote_campagne_fk FOREIGN KEY (etablissement_id, campagne_id)
        REFERENCES ent_agenda_campagne (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_agenda_campagne_hote_salle_fk FOREIGN KEY (etablissement_id, salle_id)
        REFERENCES ent_salle (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS ent_agenda_campagne_creneau (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    hote_id UUID NOT NULL,
    debut TIMESTAMPTZ NOT NULL,
    fin TIMESTAMPTZ NOT NULL,
    bloque BOOLEAN NOT NULL DEFAULT false,
    -- Dernier rendez-vous rattaché (actif, ou libéré par une annulation).
    rdv_id UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_agenda_campagne_creneau_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_agenda_campagne_creneau_hote_fk FOREIGN KEY (etablissement_id, hote_id)
        REFERENCES ent_agenda_campagne_hote (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_agenda_campagne_creneau_campagne_fk FOREIGN KEY (etablissement_id, campagne_id)
        REFERENCES ent_agenda_campagne (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_agenda_campagne_creneau_rdv_fk FOREIGN KEY (etablissement_id, rdv_id)
        REFERENCES ent_agenda_rdv (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_agenda_campagne_creneau_plage_chk CHECK (fin > debut AND fin <= debut + interval '1 hour'),
    CONSTRAINT ent_agenda_campagne_creneau_pas_de_chevauchement EXCLUDE USING gist (
        etablissement_id WITH =, hote_id WITH =, tstzrange(debut, fin) WITH &&)
);
CREATE INDEX IF NOT EXISTS ent_agenda_campagne_creneau_campagne_idx
    ON ent_agenda_campagne_creneau (etablissement_id, campagne_id, debut);

SELECT ent_rls_poser(ARRAY[
    'ent_agenda_campagne', 'ent_agenda_campagne_hote', 'ent_agenda_campagne_creneau']);
