-- 7600 — Socle 33 (visio), lot VI6 : plan de continuité pédagogique (R-VI26). Additive, rejouable.
CREATE TABLE IF NOT EXISTS public.ent_continuite_plan (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    version INTEGER NOT NULL CHECK (version >= 1),
    etat TEXT NOT NULL DEFAULT 'brouillon' CHECK (etat IN ('brouillon', 'valide', 'remplace')),
    reconduit_de UUID,
    cree_par UUID NOT NULL,
    valide_par UUID,
    valide_le TIMESTAMPTZ,
    publie_personnels_le TIMESTAMPTZ,
    resume_familles TEXT CHECK (resume_familles IS NULL OR char_length(resume_familles) <= 4000),
    publie_familles_le TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_continuite_plan_validation_chk CHECK ((etat = 'brouillon') = (valide_le IS NULL) AND (valide_le IS NULL) = (valide_par IS NULL)),
    CONSTRAINT ent_continuite_plan_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_continuite_plan_version_uq UNIQUE (etablissement_id, annee_id, version)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_continuite_plan_brouillon_uq
    ON public.ent_continuite_plan (etablissement_id, annee_id) WHERE etat = 'brouillon';
CREATE UNIQUE INDEX IF NOT EXISTS ent_continuite_plan_valide_uq
    ON public.ent_continuite_plan (etablissement_id, annee_id) WHERE etat = 'valide';

CREATE TABLE IF NOT EXISTS public.ent_continuite_cellule (
    etablissement_id UUID NOT NULL,
    plan_id UUID NOT NULL,
    personne_id UUID NOT NULL,
    fonction TEXT NOT NULL CHECK (fonction IN ('chef', 'adjoint', 'cpe', 'referent_numerique', 'gestion', 'autre')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, plan_id, personne_id),
    CONSTRAINT ent_continuite_cellule_plan_fk FOREIGN KEY (etablissement_id, plan_id)
        REFERENCES public.ent_continuite_plan (etablissement_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS public.ent_continuite_scenario (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    plan_id UUID NOT NULL,
    type TEXT NOT NULL CHECK (type IN ('hybride_demi_groupes', 'hybride_niveaux', 'distance_totale', 'classe_fermee')),
    part_synchrone_pct SMALLINT NOT NULL DEFAULT 33 CHECK (part_synchrone_pct BETWEEN 0 AND 100),
    contact_hebdo_min SMALLINT NOT NULL DEFAULT 1 CHECK (contact_hebdo_min BETWEEN 1 AND 7),
    priorites_texte TEXT CHECK (priorites_texte IS NULL OR char_length(priorites_texte) <= 4000),
    accueil_texte TEXT CHECK (accueil_texte IS NULL OR char_length(accueil_texte) <= 4000),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_continuite_scenario_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_continuite_scenario_type_uq UNIQUE (etablissement_id, plan_id, type),
    CONSTRAINT ent_continuite_scenario_plan_fk FOREIGN KEY (etablissement_id, plan_id)
        REFERENCES public.ent_continuite_plan (etablissement_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS public.ent_continuite_scenario_niveau (
    etablissement_id UUID NOT NULL,
    scenario_id UUID NOT NULL,
    niveau_id UUID NOT NULL,
    part_synchrone_pct SMALLINT NOT NULL CHECK (part_synchrone_pct BETWEEN 0 AND 100),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, scenario_id, niveau_id),
    CONSTRAINT ent_continuite_scenario_niveau_fk FOREIGN KEY (etablissement_id, scenario_id)
        REFERENCES public.ent_continuite_scenario (etablissement_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS public.ent_continuite_section (
    etablissement_id UUID NOT NULL,
    plan_id UUID NOT NULL,
    code TEXT NOT NULL CHECK (code IN ('outils', 'communication', 'materiel', 'evaluation', 'bilan', 'autre')),
    texte TEXT NOT NULL CHECK (char_length(texte) <= 8000),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, plan_id, code),
    CONSTRAINT ent_continuite_section_plan_fk FOREIGN KEY (etablissement_id, plan_id)
        REFERENCES public.ent_continuite_plan (etablissement_id, id) ON DELETE CASCADE
);

SELECT ent_rls_poser(ARRAY['ent_continuite_plan', 'ent_continuite_cellule', 'ent_continuite_scenario',
                           'ent_continuite_scenario_niveau', 'ent_continuite_section']);
