-- Socle 44, RM1 et RM5 : sous-catégories propres à l'établissement (dans une des familles fournies) et suivi des badges
-- d'accès (RSM-195) : la désactivation reste dans le système d'accès, on note seulement qu'elle est demandée puis faite.
CREATE TABLE IF NOT EXISTS public.ent_materiel_sous_categorie (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    categorie TEXT NOT NULL CHECK (char_length(categorie) BETWEEN 1 AND 40),
    libelle TEXT NOT NULL CHECK (char_length(libelle) BETWEEN 1 AND 80),
    actif BOOLEAN NOT NULL DEFAULT true,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_materiel_sous_categorie_etab_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_materiel_sous_categorie_nom_uq UNIQUE (etablissement_id, categorie, libelle)
);
SELECT public.ent_rls_poser(ARRAY['ent_materiel_sous_categorie']);

ALTER TABLE public.ent_materiel_bien ADD COLUMN IF NOT EXISTS sous_categorie_id UUID;
ALTER TABLE public.ent_materiel_bien ADD COLUMN IF NOT EXISTS badge BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE public.ent_materiel_bien ADD COLUMN IF NOT EXISTS desactivation_demandee_le TIMESTAMPTZ;
ALTER TABLE public.ent_materiel_bien ADD COLUMN IF NOT EXISTS desactivation_faite_le TIMESTAMPTZ;
