-- 2946 — Socle 47 (pilotage), lot PI2 : modèles de tableau de bord par profil (composition en tuiles Bento) et épingles personnelles
-- (`47_PILOTAGE.md` §10, §27.4). Une tuile désigne un indicateur du catalogue global ; la largeur est sur la grille de 12 colonnes. Un profil
-- sans modèle d'établissement prend le modèle par défaut du code. Le journal des consultations de tableau réutilise `ent_pil_consultation`
-- (2940, ajout seul). Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.pil_tableau_modele (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    profil_code TEXT NOT NULL CHECK (profil_code IN ('direction', 'adjoint', 'cpe', 'secretariat', 'gestion', 'professeur', 'inclusion', 'dpo')),
    modifie_par_user_id UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT pil_tableau_modele_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT pil_tableau_modele_profil_uq UNIQUE (etablissement_id, profil_code)
);

CREATE TABLE IF NOT EXISTS public.pil_tableau_modele_tuile (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    modele_id UUID NOT NULL,
    tuile_code TEXT NOT NULL CHECK (char_length(tuile_code) BETWEEN 1 AND 80),
    largeur SMALLINT NOT NULL CHECK (largeur IN (4, 6, 8, 12)),
    ordre SMALLINT NOT NULL CHECK (ordre >= 0),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT pil_tableau_modele_tuile_modele_fk FOREIGN KEY (etablissement_id, modele_id)
        REFERENCES public.pil_tableau_modele (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT pil_tableau_modele_tuile_code_uq UNIQUE (etablissement_id, modele_id, tuile_code),
    CONSTRAINT pil_tableau_modele_tuile_ordre_uq UNIQUE (etablissement_id, modele_id, ordre)
);

CREATE TABLE IF NOT EXISTS public.pil_epingle (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    user_id UUID NOT NULL,
    tuile_code TEXT NOT NULL CHECK (char_length(tuile_code) BETWEEN 1 AND 80),
    ordre SMALLINT NOT NULL CHECK (ordre >= 0),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT pil_epingle_code_uq UNIQUE (etablissement_id, user_id, tuile_code)
);

SELECT ent_rls_poser(ARRAY['pil_tableau_modele', 'pil_tableau_modele_tuile', 'pil_epingle']);
