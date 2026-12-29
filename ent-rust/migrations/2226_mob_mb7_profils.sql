-- Socle 11, lot MB7 : plafonds hors ligne raccourcis (ou profil coupé) par l'établissement (S-1102, R-MO37).
-- L'application vérifie que la durée reste sous le plafond fixé par le profil. Aucune donnée de personne.

CREATE TABLE IF NOT EXISTS public.ent_mob_profil_reglage (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    profil_code TEXT NOT NULL CHECK (char_length(profil_code) BETWEEN 1 AND 40),
    duree_max_min INTEGER CHECK (duree_max_min IS NULL OR duree_max_min > 0),
    desactive BOOLEAN NOT NULL DEFAULT false,
    modifie_par UUID NOT NULL,
    modifie_le TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (etablissement_id, profil_code)
);

SELECT ent_rls_poser(ARRAY['ent_mob_profil_reglage']);
