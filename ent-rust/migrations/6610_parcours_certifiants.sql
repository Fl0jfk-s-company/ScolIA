-- 6610 — Certificats de parcours : parcours de l'établissement, élèves inscrits, lignes rédigées par les collègues,
-- signatures des professeurs puis validation par la direction. Le certificat lui-même est un document émis par le
-- moteur de documents (numéro, code de vérification, coffre). Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_parcours (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    id UUID NOT NULL,
    nom TEXT NOT NULL CHECK (length(btrim(nom)) BETWEEN 2 AND 120),
    description TEXT NOT NULL DEFAULT '' CHECK (length(description) <= 600),
    actif BOOLEAN NOT NULL DEFAULT TRUE,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_parcours_collaborateur (
    etablissement_id UUID NOT NULL,
    parcours_id UUID NOT NULL,
    user_id UUID NOT NULL,
    PRIMARY KEY (etablissement_id, parcours_id, user_id),
    FOREIGN KEY (etablissement_id, parcours_id)
        REFERENCES public.ent_parcours (etablissement_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS public.ent_parcours_attribution (
    etablissement_id UUID NOT NULL,
    id UUID NOT NULL,
    parcours_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    statut TEXT NOT NULL DEFAULT 'brouillon'
        CHECK (statut IN ('brouillon', 'a_signer', 'a_valider', 'emis')),
    motif_retour TEXT CHECK (motif_retour IS NULL OR length(motif_retour) <= 500),
    document_id UUID,
    emis_le TIMESTAMPTZ,
    PRIMARY KEY (etablissement_id, id),
    UNIQUE (etablissement_id, parcours_id, eleve_id),
    FOREIGN KEY (etablissement_id, parcours_id)
        REFERENCES public.ent_parcours (etablissement_id, id) ON DELETE CASCADE,
    FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_parcours_ligne (
    etablissement_id UUID NOT NULL,
    id UUID NOT NULL,
    attribution_id UUID NOT NULL,
    titre TEXT NOT NULL CHECK (length(btrim(titre)) BETWEEN 2 AND 120),
    periode TEXT NOT NULL DEFAULT '' CHECK (length(periode) <= 80),
    description TEXT NOT NULL DEFAULT '' CHECK (length(description) <= 600),
    auteur UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, id),
    FOREIGN KEY (etablissement_id, attribution_id)
        REFERENCES public.ent_parcours_attribution (etablissement_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS public.ent_parcours_signataire (
    etablissement_id UUID NOT NULL,
    attribution_id UUID NOT NULL,
    user_id UUID NOT NULL,
    signe_le TIMESTAMPTZ,
    PRIMARY KEY (etablissement_id, attribution_id, user_id),
    FOREIGN KEY (etablissement_id, attribution_id)
        REFERENCES public.ent_parcours_attribution (etablissement_id, id) ON DELETE CASCADE
);

SELECT public.ent_rls_poser(ARRAY[
    'ent_parcours', 'ent_parcours_collaborateur', 'ent_parcours_attribution',
    'ent_parcours_ligne', 'ent_parcours_signataire'
]);
