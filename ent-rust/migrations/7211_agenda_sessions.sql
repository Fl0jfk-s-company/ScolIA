-- 7211 — Socle 19, lot AG6 : sessions collectives à places limitées (créneaux, inscriptions, liste d'attente,
-- pointage). Aucune colonne JSON (D-036). Rejouable.

CREATE TABLE IF NOT EXISTS ent_agenda_session (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    titre TEXT NOT NULL CHECK (length(btrim(titre)) BETWEEN 1 AND 160),
    description TEXT CHECK (description IS NULL OR length(description) <= 2000),
    nature TEXT NOT NULL CHECK (nature IN (
        'portes_ouvertes', 'atelier', 'information', 'forum', 'manifestation', 'autre')),
    qui TEXT NOT NULL CHECK (qui IN ('familles', 'eleves', 'familles_et_eleves')),
    statut TEXT NOT NULL DEFAULT 'brouillon' CHECK (statut IN ('brouillon', 'ouverte', 'close', 'annulee')),
    limite_le DATE,
    accompagnants_max SMALLINT NOT NULL DEFAULT 0 CHECK (accompagnants_max BETWEEN 0 AND 10),
    organisateur_user_id UUID NOT NULL,
    motif_annulation TEXT CHECK (motif_annulation IS NULL OR length(motif_annulation) <= 300),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_agenda_session_etab_id_uq UNIQUE (etablissement_id, id)
);

-- Public autorisé : tout l'établissement (sans cible), des niveaux ou des classes.
CREATE TABLE IF NOT EXISTS ent_agenda_session_public (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    session_id UUID NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('etablissement', 'niveau', 'classe')),
    cible_id UUID,
    CONSTRAINT ent_agenda_session_public_cible_ck CHECK ((kind = 'etablissement') = (cible_id IS NULL)),
    CONSTRAINT ent_agenda_session_public_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_agenda_session_public_fk FOREIGN KEY (etablissement_id, session_id)
        REFERENCES ent_agenda_session (etablissement_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS ent_agenda_session_creneau (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    session_id UUID NOT NULL,
    jour DATE NOT NULL,
    heure_debut TIME NOT NULL,
    heure_fin TIME NOT NULL,
    lieu TEXT CHECK (lieu IS NULL OR length(lieu) <= 160),
    capacite INTEGER NOT NULL CHECK (capacite BETWEEN 1 AND 2000),
    annule_le TIMESTAMPTZ,
    motif_annulation TEXT CHECK (motif_annulation IS NULL OR length(motif_annulation) <= 300),
    CONSTRAINT ent_agenda_session_creneau_heures_ck CHECK (heure_fin > heure_debut),
    CONSTRAINT ent_agenda_session_creneau_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_agenda_session_creneau_fk FOREIGN KEY (etablissement_id, session_id)
        REFERENCES ent_agenda_session (etablissement_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS ent_agenda_session_inscription (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    session_id UUID NOT NULL,
    creneau_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    inscrit_par_user_id UUID NOT NULL,
    origine TEXT NOT NULL CHECK (origine IN ('famille', 'eleve', 'personnel')),
    statut TEXT NOT NULL CHECK (statut IN ('inscrit', 'attente', 'annule')),
    accompagnants SMALLINT NOT NULL DEFAULT 0 CHECK (accompagnants BETWEEN 0 AND 10),
    presence TEXT CHECK (presence IS NULL OR presence IN ('present', 'absent')),
    pointe_par_user_id UUID,
    pointe_le TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
    annule_le TIMESTAMPTZ,
    annule_par_user_id UUID,
    CONSTRAINT ent_agenda_session_inscription_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_agenda_session_inscription_creneau_fk FOREIGN KEY (etablissement_id, creneau_id)
        REFERENCES ent_agenda_session_creneau (etablissement_id, id) ON DELETE CASCADE
);
-- Une inscription vivante par séance, élève et personne qui inscrit (deux responsables restent indépendants).
CREATE UNIQUE INDEX IF NOT EXISTS ent_agenda_session_inscription_uq
    ON ent_agenda_session_inscription (etablissement_id, session_id, eleve_id, inscrit_par_user_id)
    WHERE statut <> 'annule';
CREATE INDEX IF NOT EXISTS ent_agenda_session_inscription_creneau_idx
    ON ent_agenda_session_inscription (etablissement_id, creneau_id, statut, created_at);

SELECT ent_rls_poser(ARRAY[
    'ent_agenda_session', 'ent_agenda_session_public', 'ent_agenda_session_creneau',
    'ent_agenda_session_inscription'
]);
