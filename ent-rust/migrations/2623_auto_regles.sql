-- Socle 31, lot AU3a : règles de l'établissement (forme normalisée, aucun JSON). Une règle a des versions ; une version
-- porte sa population, ses limites, ses conditions et ses effets. Le catalogue (déclencheurs, faits, effets) est dans le code.

CREATE TABLE IF NOT EXISTS public.ent_auto_regle (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    titre TEXT NOT NULL CHECK (length(btrim(titre)) BETWEEN 1 AND 120),
    proprietaire_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_auto_regle_uq UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_auto_regle_version (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    regle_id UUID NOT NULL,
    numero INTEGER NOT NULL CHECK (numero >= 1),
    etat TEXT NOT NULL DEFAULT 'brouillon' CHECK (etat IN ('brouillon', 'active', 'suspendue', 'archivee')),
    declencheur_code TEXT NOT NULL CHECK (declencheur_code ~ '^[a-z][a-z0-9_.]{2,63}$'),
    population_type TEXT NOT NULL CHECK (population_type IN ('tous', 'niveau', 'regime', 'internes')),
    population_valeur TEXT CHECK (population_valeur IS NULL OR length(population_valeur) BETWEEN 1 AND 40),
    au_moins SMALLINT CHECK (au_moins IS NULL OR au_moins BETWEEN 1 AND 5),
    jours_ouvres_seulement BOOLEAN NOT NULL DEFAULT true,
    une_fois_par TEXT NOT NULL CHECK (une_fois_par IN ('jour', 'semaine', 'mois')),
    plafond_jour INTEGER NOT NULL DEFAULT 50 CHECK (plafond_jour BETWEEN 1 AND 500),
    redige_par UUID NOT NULL,
    valide_par UUID,
    valide_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_auto_regle_version_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_auto_regle_version_numero_uq UNIQUE (etablissement_id, regle_id, numero),
    CONSTRAINT ent_auto_regle_version_regle_fk FOREIGN KEY (etablissement_id, regle_id)
        REFERENCES public.ent_auto_regle (etablissement_id, id),
    CONSTRAINT ent_auto_regle_version_population_chk CHECK (
        (population_type IN ('tous', 'internes') AND population_valeur IS NULL)
        OR (population_type IN ('niveau', 'regime') AND population_valeur IS NOT NULL)),
    -- Quatre yeux : la personne qui valide n'est jamais celle qui a rédigé (R-AU14).
    CONSTRAINT ent_auto_regle_version_quatre_yeux_chk CHECK (valide_par IS NULL OR valide_par <> redige_par),
    CONSTRAINT ent_auto_regle_version_active_chk CHECK (etat NOT IN ('active', 'suspendue') OR valide_par IS NOT NULL)
);
-- Une seule version active par règle.
CREATE UNIQUE INDEX IF NOT EXISTS ent_auto_regle_version_active_uq
    ON public.ent_auto_regle_version (etablissement_id, regle_id) WHERE etat = 'active';

CREATE TABLE IF NOT EXISTS public.ent_auto_regle_condition (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    version_id UUID NOT NULL,
    rang SMALLINT NOT NULL CHECK (rang BETWEEN 1 AND 5),
    fait_code TEXT NOT NULL CHECK (fait_code ~ '^[a-z][a-z0-9_.]{2,63}$'),
    operateur TEXT NOT NULL CHECK (operateur IN ('eq', 'ne', 'gt', 'ge', 'lt', 'le')),
    type_valeur TEXT NOT NULL CHECK (type_valeur IN ('entier', 'booleen', 'code')),
    valeur_entier BIGINT,
    valeur_booleen BOOLEAN,
    valeur_code TEXT CHECK (valeur_code IS NULL OR length(valeur_code) <= 40),
    fenetre_jours SMALLINT CHECK (fenetre_jours IS NULL OR fenetre_jours BETWEEN 1 AND 366),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_auto_regle_condition_rang_uq UNIQUE (etablissement_id, version_id, rang),
    CONSTRAINT ent_auto_regle_condition_version_fk FOREIGN KEY (etablissement_id, version_id)
        REFERENCES public.ent_auto_regle_version (etablissement_id, id),
    CONSTRAINT ent_auto_regle_condition_valeur_chk CHECK (
        (type_valeur = 'entier' AND valeur_entier IS NOT NULL AND valeur_booleen IS NULL AND valeur_code IS NULL)
        OR (type_valeur = 'booleen' AND valeur_booleen IS NOT NULL AND valeur_entier IS NULL AND valeur_code IS NULL)
        OR (type_valeur = 'code' AND valeur_code IS NOT NULL AND valeur_entier IS NULL AND valeur_booleen IS NULL))
);

CREATE TABLE IF NOT EXISTS public.ent_auto_regle_effet (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    version_id UUID NOT NULL,
    rang SMALLINT NOT NULL CHECK (rang BETWEEN 1 AND 3),
    effet_code TEXT NOT NULL CHECK (effet_code IN ('tache.creer', 'information.interne', 'brouillon.preparer', 'suivi.ajouter', 'rappel.planifier')),
    destinataire_type TEXT NOT NULL CHECK (destinataire_type IN ('direction', 'compte')),
    destinataire_compte_id UUID,
    titre TEXT NOT NULL CHECK (length(btrim(titre)) BETWEEN 1 AND 100),
    echeance_jours SMALLINT CHECK (echeance_jours IS NULL OR echeance_jours BETWEEN 1 AND 365),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_auto_regle_effet_rang_uq UNIQUE (etablissement_id, version_id, rang),
    CONSTRAINT ent_auto_regle_effet_version_fk FOREIGN KEY (etablissement_id, version_id)
        REFERENCES public.ent_auto_regle_version (etablissement_id, id),
    CONSTRAINT ent_auto_regle_effet_destinataire_chk CHECK (
        (destinataire_type = 'direction' AND destinataire_compte_id IS NULL)
        OR (destinataire_type = 'compte' AND destinataire_compte_id IS NOT NULL))
);

SELECT public.ent_rls_poser(ARRAY['ent_auto_regle', 'ent_auto_regle_version', 'ent_auto_regle_condition', 'ent_auto_regle_effet']);
