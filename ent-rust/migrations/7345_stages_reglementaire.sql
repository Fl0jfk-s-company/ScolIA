-- 7345 — Socle 39, lot ST2 : contrôles réglementaires complets. Déclarations de dérogation « travaux réglementés »
-- de l'établissement (STG-104), compléments réglementaires d'un stage (STG-171, STG-188, STG-189, gratification,
-- habilitation requise), avis d'aptitude sans contenu médical (STG-172, STG-173), habilitations électriques
-- (STG-352), dérogations d'exigences non légales (STG-193). Additive, rejouable, sans JSON.

CREATE TABLE IF NOT EXISTS public.ent_stage_derogation_etab (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    declaree_le DATE NOT NULL,
    formations TEXT NOT NULL CHECK (char_length(btrim(formations)) BETWEEN 1 AND 500),
    lieux TEXT NOT NULL CHECK (char_length(btrim(lieux)) BETWEEN 1 AND 500),
    reference TEXT CHECK (reference IS NULL OR char_length(reference) <= 120),
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_derogation_etab_uq UNIQUE (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_stage_derogation_etab_date_idx
    ON public.ent_stage_derogation_etab (etablissement_id, declaree_le DESC);

CREATE TABLE IF NOT EXISTS public.ent_stage_reglement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    stage_id UUID NOT NULL,
    travaux_description TEXT CHECK (travaux_description IS NULL OR char_length(travaux_description) <= 500),
    derogation_organisme_le DATE,
    habilitation_requise BOOLEAN NOT NULL DEFAULT false,
    gratification_horaire_centimes INTEGER
        CHECK (gratification_horaire_centimes IS NULL OR gratification_horaire_centimes BETWEEN 1 AND 100000),
    derogation_duree_minutes SMALLINT NOT NULL DEFAULT 0 CHECK (derogation_duree_minutes BETWEEN 0 AND 300),
    derogation_duree_reference TEXT
        CHECK (derogation_duree_reference IS NULL OR char_length(btrim(derogation_duree_reference)) BETWEEN 1 AND 200),
    nuit_autorisee_le DATE,
    nuit_autorisee_par UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_reglement_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_reglement_stage_uq UNIQUE (etablissement_id, stage_id),
    CONSTRAINT ent_stage_reglement_duree_chk
        CHECK (derogation_duree_minutes = 0 OR derogation_duree_reference IS NOT NULL),
    CONSTRAINT ent_stage_reglement_stage_fk FOREIGN KEY (etablissement_id, stage_id)
        REFERENCES public.ent_stage (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_stage_aptitude (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    stage_id UUID NOT NULL,
    demandee_le DATE NOT NULL,
    demandee_par UUID NOT NULL,
    avis TEXT CHECK (avis IS NULL OR avis IN ('oui', 'non', 'a_revoir')),
    rendu_le DATE,
    valide_jusqu_au DATE,
    rendu_par UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_aptitude_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_aptitude_rendu_chk CHECK (
        (avis IS NULL) = (rendu_le IS NULL) AND (avis IS NULL) = (valide_jusqu_au IS NULL)
        AND (avis IS NULL) = (rendu_par IS NULL)),
    CONSTRAINT ent_stage_aptitude_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_stage_aptitude_stage_fk FOREIGN KEY (etablissement_id, stage_id)
        REFERENCES public.ent_stage (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_stage_aptitude_eleve_idx
    ON public.ent_stage_aptitude (etablissement_id, eleve_id, rendu_le DESC);
CREATE UNIQUE INDEX IF NOT EXISTS ent_stage_aptitude_attente_uq
    ON public.ent_stage_aptitude (etablissement_id, stage_id) WHERE avis IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_stage_habilitation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    titre TEXT NOT NULL CHECK (char_length(btrim(titre)) BETWEEN 1 AND 60),
    delivree_le DATE NOT NULL,
    valide_jusqu_au DATE,
    carnet_formation BOOLEAN NOT NULL,
    copie_reference TEXT CHECK (copie_reference IS NULL OR char_length(copie_reference) <= 200),
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_habilitation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_habilitation_bornes_chk CHECK (valide_jusqu_au IS NULL OR valide_jusqu_au >= delivree_le),
    CONSTRAINT ent_stage_habilitation_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_stage_habilitation_eleve_idx
    ON public.ent_stage_habilitation (etablissement_id, eleve_id);

CREATE TABLE IF NOT EXISTS public.ent_stage_exigence_derogation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    stage_id UUID NOT NULL,
    code TEXT NOT NULL CHECK (code IN ('periode', 'activites')),
    motif TEXT NOT NULL CHECK (char_length(btrim(motif)) BETWEEN 1 AND 500),
    accordee_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_stage_exigence_derogation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_exigence_derogation_uq UNIQUE (etablissement_id, stage_id, code),
    CONSTRAINT ent_stage_exigence_derogation_stage_fk FOREIGN KEY (etablissement_id, stage_id)
        REFERENCES public.ent_stage (etablissement_id, id) ON DELETE RESTRICT
);

SELECT ent_rls_poser(ARRAY['ent_stage_derogation_etab', 'ent_stage_reglement', 'ent_stage_aptitude',
    'ent_stage_habilitation', 'ent_stage_exigence_derogation']);
