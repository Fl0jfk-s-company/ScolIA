-- 2942 — Socle 47 (pilotage), lot PI1 : paramètres de l'établissement par indicateur (masquage, seuil k relevé), périodes de calcul
-- et modalités des axes (`47_PILOTAGE.md` §27.2). L'établissement peut **relever** le seuil k, jamais le baisser (S-4700, CHECK k >= 5 ;
-- la borne propre à l'indicateur est contrôlée par le service). Une période est choisie dans le calendrier, jamais libre (§8.1 règle 6).
-- Aucune colonne JSON ni tableau. Additive et rejouable ; RLS posée dans la migration.

CREATE TABLE IF NOT EXISTS public.pil_parametre_indicateur (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    indicateur_code TEXT NOT NULL REFERENCES public.ref_pil_indicateur (code),
    masque BOOLEAN NOT NULL DEFAULT false,
    k SMALLINT CHECK (k IS NULL OR k >= 5),
    active_le DATE,
    desactive_le DATE,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT pil_parametre_indicateur_uq UNIQUE (etablissement_id, indicateur_code),
    CONSTRAINT pil_parametre_indicateur_dates_chk CHECK (desactive_le IS NULL OR active_le IS NULL OR desactive_le >= active_le)
);

CREATE TABLE IF NOT EXISTS public.pil_periode (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL REFERENCES public.ent_annee_scolaire (id),
    nature TEXT NOT NULL CHECK (nature IN ('jour', 'semaine', 'mois', 'periode_evaluation', 'trimestre', 'annee')),
    debut DATE NOT NULL,
    fin DATE NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT pil_periode_dates_chk CHECK (debut <= fin),
    CONSTRAINT pil_periode_uq UNIQUE (etablissement_id, nature, debut, fin),
    CONSTRAINT pil_periode_etab_id_uq UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.pil_modalite (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    axe_code TEXT NOT NULL REFERENCES public.ref_pil_axe (code),
    cle_source UUID,
    code TEXT CHECK (code IS NULL OR char_length(code) BETWEEN 1 AND 60),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120),
    ordre SMALLINT NOT NULL DEFAULT 100,
    valide_du DATE NOT NULL,
    valide_au DATE,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT pil_modalite_cle_chk CHECK (cle_source IS NOT NULL OR code IS NOT NULL),
    CONSTRAINT pil_modalite_dates_chk CHECK (valide_au IS NULL OR valide_au >= valide_du),
    CONSTRAINT pil_modalite_etab_id_uq UNIQUE (etablissement_id, id)
);

SELECT ent_rls_poser(ARRAY['pil_parametre_indicateur', 'pil_periode', 'pil_modalite']);
