-- 7683 — Socle 47 (pilotage), lots PI5 et PI6 : rapports aux instances (chiffres figés à la validation, errata datés) et campagnes d'enquête
-- (pré-remplies depuis les indicateurs, validées par la direction, transmises par une personne hors de ScolIA). Aucune donnée nominative.
-- Additive et rejouable ; aucun effacement (une section retirée est datée).

CREATE TABLE IF NOT EXISTS public.pil_rapport (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    trame TEXT NOT NULL CHECK (char_length(trame) BETWEEN 1 AND 40),
    titre TEXT NOT NULL CHECK (char_length(btrim(titre)) BETWEEN 1 AND 200),
    periode_id UUID NOT NULL,
    etat TEXT NOT NULL DEFAULT 'brouillon' CHECK (etat IN ('brouillon', 'fige')),
    fige_le TIMESTAMPTZ,
    instance_libelle TEXT CHECK (instance_libelle IS NULL OR char_length(instance_libelle) <= 120),
    seance_le DATE,
    reference_deliberation TEXT CHECK (reference_deliberation IS NULL OR char_length(reference_deliberation) <= 120),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT pil_rapport_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT pil_rapport_periode_fk FOREIGN KEY (etablissement_id, periode_id) REFERENCES public.pil_periode (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.pil_rapport_section (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    rapport_id UUID NOT NULL,
    ordre INTEGER NOT NULL,
    titre TEXT NOT NULL CHECK (char_length(btrim(titre)) BETWEEN 1 AND 200),
    texte TEXT NOT NULL DEFAULT '' CHECK (char_length(texte) <= 5000),
    indicateur_code TEXT CHECK (indicateur_code IS NULL OR char_length(indicateur_code) <= 80),
    retire_le TIMESTAMPTZ,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT pil_rapport_section_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT pil_rapport_section_fk FOREIGN KEY (etablissement_id, rapport_id) REFERENCES public.pil_rapport (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.pil_rapport_chiffre (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    section_id UUID NOT NULL,
    ordre INTEGER NOT NULL,
    cellule TEXT NOT NULL,
    valeur TEXT NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT pil_rapport_chiffre_fk FOREIGN KEY (etablissement_id, section_id) REFERENCES public.pil_rapport_section (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.pil_rapport_erratum (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    rapport_id UUID NOT NULL,
    texte TEXT NOT NULL CHECK (char_length(btrim(texte)) BETWEEN 1 AND 1000),
    auteur_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT pil_rapport_erratum_fk FOREIGN KEY (etablissement_id, rapport_id) REFERENCES public.pil_rapport (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.pil_enquete_campagne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    modele TEXT NOT NULL CHECK (char_length(modele) BETWEEN 1 AND 20),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 200),
    periode_id UUID NOT NULL,
    echeance DATE NOT NULL,
    etat TEXT NOT NULL DEFAULT 'en_preparation' CHECK (etat IN ('en_preparation', 'a_valider', 'validee', 'transmise', 'close_sans_reponse', 'remplacee')),
    version INTEGER NOT NULL DEFAULT 1,
    precedent_id UUID,
    motif TEXT CHECK (motif IS NULL OR char_length(motif) <= 500),
    transmise_le DATE,
    canal TEXT CHECK (canal IS NULL OR char_length(canal) <= 120),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT pil_enquete_campagne_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT pil_enquete_campagne_periode_fk FOREIGN KEY (etablissement_id, periode_id) REFERENCES public.pil_periode (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.pil_enquete_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    ordre INTEGER NOT NULL,
    rubrique TEXT NOT NULL CHECK (char_length(btrim(rubrique)) BETWEEN 1 AND 300),
    valeur TEXT CHECK (valeur IS NULL OR char_length(valeur) <= 200),
    source TEXT NOT NULL CHECK (source IN ('calcul', 'saisie')),
    explication TEXT CHECK (explication IS NULL OR char_length(explication) <= 500),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT pil_enquete_ligne_fk FOREIGN KEY (etablissement_id, campagne_id) REFERENCES public.pil_enquete_campagne (etablissement_id, id)
);

SELECT ent_rls_poser(ARRAY['pil_rapport', 'pil_rapport_section', 'pil_rapport_chiffre', 'pil_rapport_erratum', 'pil_enquete_campagne', 'pil_enquete_ligne']);
