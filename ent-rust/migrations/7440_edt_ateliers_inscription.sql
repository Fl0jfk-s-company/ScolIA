-- 7440 — Socle 10 (emploi du temps), lot T14 : ateliers à inscription (docs/socles/10_EMPLOI_DU_TEMPS.md §21.6, EDT-209,
-- EDT-210, CL-81).
--
-- * Une campagne = UN cycle (du … au …) ; un autre cycle est une autre campagne.
-- * Public : classes et/ou groupes existants. Atelier : salle, cours (public d'inscrits, socle 5) et intervenant facultatifs.
-- * Vœux ordonnés (rang 1 à 5) ; au plus UN atelier par élève et par campagne.
-- * `graine` : tirage au sort départageant les demandes égales, enregistrée pour rejouer la répartition.
-- Additive, rejouable (E8). Aucune colonne JSON ni tableau (D-036). RLS d'établissement posée ici.

CREATE TABLE IF NOT EXISTS ent_edt_choix_campagne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120),
    du DATE NOT NULL,
    au DATE NOT NULL,
    nb_voeux SMALLINT NOT NULL CHECK (nb_voeux BETWEEN 1 AND 5),
    -- Vrai : tout élève du public doit avoir un atelier (AP) ; faux : facultatif (clubs).
    obligatoire BOOLEAN NOT NULL DEFAULT false,
    etat TEXT NOT NULL DEFAULT 'brouillon'
        CHECK (etat IN ('brouillon', 'ouverte', 'close', 'repartie', 'publiee')),
    graine BIGINT,
    ouverte_le TIMESTAMPTZ,
    close_le TIMESTAMPTZ,
    repartie_le TIMESTAMPTZ,
    publiee_le TIMESTAMPTZ,
    publiee_par UUID,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_edt_choix_campagne_dates_chk CHECK (au >= du),
    CONSTRAINT ent_edt_choix_campagne_publiee_chk CHECK ((etat = 'publiee') = (publiee_le IS NOT NULL)),
    CONSTRAINT ent_edt_choix_campagne_id_etab_uq UNIQUE (id, etablissement_id),
    CONSTRAINT ent_edt_choix_campagne_annee_fk FOREIGN KEY (annee_id, etablissement_id)
        REFERENCES ent_annee_scolaire (id, etablissement_id)
);
CREATE INDEX IF NOT EXISTS ent_edt_choix_campagne_annee_idx ON ent_edt_choix_campagne (etablissement_id, annee_id, du);

CREATE TABLE IF NOT EXISTS ent_edt_choix_public (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    classe_id UUID,
    groupe_id UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_edt_choix_public_cible_chk CHECK ((classe_id IS NULL) <> (groupe_id IS NULL)),
    CONSTRAINT ent_edt_choix_public_campagne_fk FOREIGN KEY (campagne_id, etablissement_id)
        REFERENCES ent_edt_choix_campagne (id, etablissement_id) ON DELETE CASCADE,
    CONSTRAINT ent_edt_choix_public_classe_fk FOREIGN KEY (classe_id, etablissement_id)
        REFERENCES ent_classe (id, etablissement_id),
    CONSTRAINT ent_edt_choix_public_groupe_fk FOREIGN KEY (groupe_id, etablissement_id)
        REFERENCES ent_groupe (id, etablissement_id)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_edt_choix_public_uq
    ON ent_edt_choix_public (campagne_id, coalesce(classe_id, groupe_id));

CREATE TABLE IF NOT EXISTS ent_edt_choix_session (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120),
    description TEXT CHECK (description IS NULL OR char_length(description) <= 500),
    capacite SMALLINT NOT NULL CHECK (capacite BETWEEN 1 AND 500),
    salle_id UUID,
    cours_id UUID,
    intervenant_user_id UUID REFERENCES ent_user (id),
    jour_semaine SMALLINT CHECK (jour_semaine IS NULL OR jour_semaine BETWEEN 1 AND 7),
    heure_debut TIME,
    heure_fin TIME,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_edt_choix_session_heures_chk CHECK (
        (heure_debut IS NULL) = (heure_fin IS NULL) AND (heure_debut IS NULL OR heure_fin > heure_debut)),
    CONSTRAINT ent_edt_choix_session_id_etab_uq UNIQUE (id, etablissement_id),
    CONSTRAINT ent_edt_choix_session_id_campagne_uq UNIQUE (id, campagne_id),
    CONSTRAINT ent_edt_choix_session_campagne_fk FOREIGN KEY (campagne_id, etablissement_id)
        REFERENCES ent_edt_choix_campagne (id, etablissement_id) ON DELETE CASCADE,
    CONSTRAINT ent_edt_choix_session_salle_fk FOREIGN KEY (salle_id, etablissement_id)
        REFERENCES ent_salle (id, etablissement_id),
    CONSTRAINT ent_edt_choix_session_cours_fk FOREIGN KEY (cours_id, etablissement_id)
        REFERENCES ent_cours (id, etablissement_id)
);
CREATE INDEX IF NOT EXISTS ent_edt_choix_session_campagne_idx ON ent_edt_choix_session (etablissement_id, campagne_id);

CREATE TABLE IF NOT EXISTS ent_edt_choix (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    rang SMALLINT NOT NULL CHECK (rang BETWEEN 1 AND 5),
    session_id UUID NOT NULL,
    saisi_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (campagne_id, eleve_id, rang),
    CONSTRAINT ent_edt_choix_session_uq UNIQUE (campagne_id, eleve_id, session_id),
    CONSTRAINT ent_edt_choix_campagne_fk FOREIGN KEY (campagne_id, etablissement_id)
        REFERENCES ent_edt_choix_campagne (id, etablissement_id) ON DELETE CASCADE,
    CONSTRAINT ent_edt_choix_atelier_fk FOREIGN KEY (session_id, campagne_id)
        REFERENCES ent_edt_choix_session (id, campagne_id) ON DELETE CASCADE,
    CONSTRAINT ent_edt_choix_eleve_fk FOREIGN KEY (eleve_id, etablissement_id)
        REFERENCES ent_eleve (id, etablissement_id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_edt_choix_eleve_idx ON ent_edt_choix (etablissement_id, eleve_id);

CREATE TABLE IF NOT EXISTS ent_edt_choix_affectation (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    session_id UUID NOT NULL,
    -- Rang du vœu obtenu ; NULL : atelier hors vœux.
    rang SMALLINT CHECK (rang IS NULL OR rang BETWEEN 1 AND 5),
    manuel BOOLEAN NOT NULL DEFAULT false,
    par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (campagne_id, eleve_id),
    CONSTRAINT ent_edt_choix_affectation_campagne_fk FOREIGN KEY (campagne_id, etablissement_id)
        REFERENCES ent_edt_choix_campagne (id, etablissement_id) ON DELETE CASCADE,
    CONSTRAINT ent_edt_choix_affectation_atelier_fk FOREIGN KEY (session_id, campagne_id)
        REFERENCES ent_edt_choix_session (id, campagne_id) ON DELETE CASCADE,
    CONSTRAINT ent_edt_choix_affectation_eleve_fk FOREIGN KEY (eleve_id, etablissement_id)
        REFERENCES ent_eleve (id, etablissement_id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_edt_choix_affectation_eleve_idx ON ent_edt_choix_affectation (etablissement_id, eleve_id);

SELECT ent_rls_poser(ARRAY['ent_edt_choix_campagne', 'ent_edt_choix_public', 'ent_edt_choix_session', 'ent_edt_choix',
                           'ent_edt_choix_affectation']);
