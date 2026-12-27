-- 7210 — Socle 19, lot AG7 : réunions (ordre du jour, convocation, émargement, compte rendu, suites).
-- Une réunion complète un événement de l'agenda (2381), qui porte date, lieu, participants et réponses.
-- Aucune colonne élève, aucune colonne JSON (D-036). Rejouable.

CREATE TABLE IF NOT EXISTS ent_reunion (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    evenement_id UUID NOT NULL,
    type_reunion TEXT NOT NULL CHECK (type_reunion IN (
        'equipe', 'conseil_pedagogique', 'equipe_educative', 'parents', 'instance', 'autre')),
    secretaire_user_id UUID,
    convoquee_le TIMESTAMPTZ,
    compte_rendu TEXT CHECK (compte_rendu IS NULL OR length(compte_rendu) <= 20000),
    cr_diffuse_le TIMESTAMPTZ,
    cr_diffuse_par_user_id UUID,
    version INTEGER NOT NULL DEFAULT 1 CHECK (version > 0),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_reunion_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_reunion_evenement_uq UNIQUE (etablissement_id, evenement_id),
    CONSTRAINT ent_reunion_evenement_fk FOREIGN KEY (etablissement_id, evenement_id)
        REFERENCES ent_agenda_evenement (etablissement_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS ent_reunion_point (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    reunion_id UUID NOT NULL,
    rang SMALLINT NOT NULL CHECK (rang BETWEEN 1 AND 40),
    intitule TEXT NOT NULL CHECK (length(btrim(intitule)) BETWEEN 1 AND 200),
    nature TEXT NOT NULL CHECK (nature IN ('information', 'debat', 'vote')),
    rapporteur_user_id UUID,
    duree_min SMALLINT CHECK (duree_min IS NULL OR duree_min BETWEEN 1 AND 480),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_reunion_point_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_reunion_point_rang_uq UNIQUE (etablissement_id, reunion_id, rang),
    CONSTRAINT ent_reunion_point_reunion_fk FOREIGN KEY (etablissement_id, reunion_id)
        REFERENCES ent_reunion (etablissement_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS ent_reunion_presence (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    reunion_id UUID NOT NULL,
    user_id UUID NOT NULL,
    etat TEXT NOT NULL CHECK (etat IN ('present', 'retard', 'excuse', 'absent')),
    -- Signature par l'intéressé(e) ; NULL quand la présence est saisie par le secrétaire de séance.
    emarge_le TIMESTAMPTZ,
    saisi_par_user_id UUID NOT NULL,
    saisi_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, reunion_id, user_id),
    CONSTRAINT ent_reunion_presence_reunion_fk FOREIGN KEY (etablissement_id, reunion_id)
        REFERENCES ent_reunion (etablissement_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS ent_reunion_suite (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    reunion_id UUID NOT NULL,
    texte TEXT NOT NULL CHECK (length(btrim(texte)) BETWEEN 1 AND 300),
    responsable_user_id UUID NOT NULL,
    echeance DATE,
    faite_le TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_reunion_suite_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_reunion_suite_reunion_fk FOREIGN KEY (etablissement_id, reunion_id)
        REFERENCES ent_reunion (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_reunion_suite_resp_idx
    ON ent_reunion_suite (etablissement_id, responsable_user_id) WHERE faite_le IS NULL;

SELECT ent_rls_poser(ARRAY[
    'ent_reunion', 'ent_reunion_point', 'ent_reunion_presence', 'ent_reunion_suite'
]);
