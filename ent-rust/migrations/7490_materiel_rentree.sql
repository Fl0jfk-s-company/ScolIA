-- 7490 — Socle 44, lot RM8 : prévision et préparation de rentrée (besoins à commander, tâches). Les manuels sont traités
-- ailleurs (CDI). Aucune donnée d'élève : des effectifs et des quantités. Additive et rejouable. RLS posée.

CREATE TABLE IF NOT EXISTS public.ent_materiel_rentree_reglage (
    etablissement_id UUID PRIMARY KEY CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    marge_pct INTEGER NOT NULL DEFAULT 5 CHECK (marge_pct BETWEEN 0 AND 50),
    rappel_jours INTEGER NOT NULL DEFAULT 7 CHECK (rappel_jours BETWEEN 0 AND 60),
    modifie_par UUID NOT NULL,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS public.ent_materiel_rentree_besoin (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL REFERENCES public.ent_annee_scolaire (id) ON DELETE RESTRICT,
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 200),
    categorie TEXT NOT NULL CHECK (categorie IN
        ('informatique', 'audiovisuel', 'manuel', 'cle', 'sport', 'laboratoire', 'mobilier', 'autre')),
    niveau TEXT CHECK (niveau IS NULL OR char_length(niveau) <= 60),
    base TEXT NOT NULL CHECK (base IN ('eleve', 'classe', 'fixe')),
    quantite INTEGER NOT NULL CHECK (quantite BETWEEN 1 AND 100000),
    effectif_prevu INTEGER CHECK (effectif_prevu IS NULL OR effectif_prevu BETWEEN 0 AND 100000),
    stock_saisi INTEGER CHECK (stock_saisi IS NULL OR stock_saisi BETWEEN 0 AND 1000000),
    actif BOOLEAN NOT NULL DEFAULT true,
    version INTEGER NOT NULL DEFAULT 1,
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS ent_materiel_rentree_besoin_idx
    ON public.ent_materiel_rentree_besoin (etablissement_id, annee_id) WHERE actif;

CREATE TABLE IF NOT EXISTS public.ent_materiel_rentree_tache (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL REFERENCES public.ent_annee_scolaire (id) ON DELETE RESTRICT,
    modele_code TEXT CHECK (modele_code IS NULL OR char_length(modele_code) <= 40),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 200),
    echeance DATE NOT NULL,
    responsable_user_id UUID,
    fait_le TIMESTAMPTZ,
    fait_par_user_id UUID,
    retiree_le TIMESTAMPTZ,
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_materiel_rentree_tache_fait_chk CHECK ((fait_le IS NULL) = (fait_par_user_id IS NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_materiel_rentree_tache_modele_uq
    ON public.ent_materiel_rentree_tache (etablissement_id, annee_id, modele_code) WHERE modele_code IS NOT NULL;
CREATE INDEX IF NOT EXISTS ent_materiel_rentree_tache_idx
    ON public.ent_materiel_rentree_tache (etablissement_id, annee_id, echeance);

SELECT ent_rls_poser(ARRAY['ent_materiel_rentree_reglage', 'ent_materiel_rentree_besoin', 'ent_materiel_rentree_tache']);
