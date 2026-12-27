-- 7212 — Socle 19, lot AG6b : programmes d'interventions par classe (responsables, séances types,
-- positionnements et leur fil de faits). Aucune colonne élève, aucune colonne JSON (D-036). Rejouable.

CREATE TABLE IF NOT EXISTS ent_agenda_programme (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    intitule TEXT NOT NULL CHECK (length(btrim(intitule)) BETWEEN 1 AND 160),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_agenda_programme_etab_id_uq UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS ent_agenda_programme_resp (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    programme_id UUID NOT NULL,
    user_id UUID NOT NULL,
    PRIMARY KEY (etablissement_id, programme_id, user_id),
    CONSTRAINT ent_agenda_programme_resp_fk FOREIGN KEY (etablissement_id, programme_id)
        REFERENCES ent_agenda_programme (etablissement_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS ent_agenda_seance_type (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    programme_id UUID NOT NULL,
    niveau_id UUID NOT NULL,
    rang SMALLINT NOT NULL CHECK (rang BETWEEN 1 AND 20),
    theme TEXT NOT NULL CHECK (length(btrim(theme)) BETWEEN 1 AND 200),
    contrainte TEXT NOT NULL CHECK (contrainte IN ('libre', 'sante_social', 'exterieur')),
    CONSTRAINT ent_agenda_seance_type_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_agenda_seance_type_rang_uq UNIQUE (etablissement_id, programme_id, niveau_id, rang),
    CONSTRAINT ent_agenda_seance_type_fk FOREIGN KEY (etablissement_id, programme_id)
        REFERENCES ent_agenda_programme (etablissement_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS ent_agenda_positionnement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    seance_type_id UUID NOT NULL,
    classe_id UUID NOT NULL,
    intervenant_user_id UUID,
    intervenant_externe TEXT CHECK (intervenant_externe IS NULL OR length(btrim(intervenant_externe)) BETWEEN 1 AND 160),
    propose_par_user_id UUID NOT NULL,
    idee TEXT CHECK (idee IS NULL OR length(idee) <= 2000),
    jour DATE,
    heure_debut TIME,
    heure_fin TIME,
    lieu TEXT CHECK (lieu IS NULL OR length(lieu) <= 160),
    statut TEXT NOT NULL CHECK (statut IN ('propose', 'valide', 'modifications_demandees', 'refuse', 'retire')),
    commentaire TEXT CHECK (commentaire IS NULL OR length(commentaire) <= 500),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_agenda_positionnement_qui_ck
        CHECK ((intervenant_user_id IS NULL) <> (intervenant_externe IS NULL)),
    CONSTRAINT ent_agenda_positionnement_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_agenda_positionnement_fk FOREIGN KEY (etablissement_id, seance_type_id)
        REFERENCES ent_agenda_seance_type (etablissement_id, id) ON DELETE CASCADE
);
-- Un positionnement actif par (séance type, classe) ; un refus ou un retrait libère la classe.
CREATE UNIQUE INDEX IF NOT EXISTS ent_agenda_positionnement_actif_uq
    ON ent_agenda_positionnement (etablissement_id, seance_type_id, classe_id)
    WHERE statut NOT IN ('refuse', 'retire');

CREATE TABLE IF NOT EXISTS ent_agenda_positionnement_fait (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    positionnement_id UUID NOT NULL,
    fait TEXT NOT NULL CHECK (fait IN ('propose', 'revise', 'valide', 'modifications_demandees', 'refuse', 'retire')),
    par_user_id UUID NOT NULL,
    commentaire TEXT CHECK (commentaire IS NULL OR length(commentaire) <= 500),
    created_at TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
    CONSTRAINT ent_agenda_positionnement_fait_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_agenda_positionnement_fait_fk FOREIGN KEY (etablissement_id, positionnement_id)
        REFERENCES ent_agenda_positionnement (etablissement_id, id) ON DELETE CASCADE
);

SELECT ent_rls_poser(ARRAY[
    'ent_agenda_programme', 'ent_agenda_programme_resp', 'ent_agenda_seance_type',
    'ent_agenda_positionnement', 'ent_agenda_positionnement_fait'
]);
