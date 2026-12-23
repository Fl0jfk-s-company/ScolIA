-- 2991 — Socle 48 (comptabilité), lot CG19 : paramètres réglementaires datés et notes de version (R-CG33). Un seuil, un taux, une
-- référence de texte ou un format n'est jamais codé : c'est une valeur datée, avec sa source, en ajout seul. Une valeur ne se réécrit
-- pas (elle a servi à des états) : on fixe la suivante, à une date postérieure. Les notes de version réglementaire sont en ajout seul.
-- Aucune colonne JSON ni tableau. Additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_cg_parametre (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    cle TEXT NOT NULL CHECK (cle ~ '^[a-z0-9_]{3,80}$'),
    genre TEXT NOT NULL CHECK (genre IN ('montant_centimes', 'taux_bp', 'texte')),
    valeur_centimes BIGINT CHECK (valeur_centimes IS NULL OR valeur_centimes >= 0),
    valeur_bp INTEGER CHECK (valeur_bp IS NULL OR valeur_bp BETWEEN 0 AND 10000),
    valeur_texte TEXT CHECK (valeur_texte IS NULL OR length(btrim(valeur_texte)) BETWEEN 1 AND 300),
    valide_du DATE NOT NULL,
    source TEXT NOT NULL CHECK (length(btrim(source)) BETWEEN 3 AND 300),
    fixe_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    fixe_le TIMESTAMPTZ NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_parametre_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_parametre_date_uq UNIQUE (etablissement_id, cle, valide_du),
    CONSTRAINT ent_cg_parametre_genre_chk CHECK (
        (genre = 'montant_centimes' AND valeur_centimes IS NOT NULL AND valeur_bp IS NULL AND valeur_texte IS NULL)
     OR (genre = 'taux_bp' AND valeur_bp IS NOT NULL AND valeur_centimes IS NULL AND valeur_texte IS NULL)
     OR (genre = 'texte' AND valeur_texte IS NOT NULL AND valeur_centimes IS NULL AND valeur_bp IS NULL))
);
CREATE INDEX IF NOT EXISTS ent_cg_parametre_cle_idx ON public.ent_cg_parametre (etablissement_id, cle, valide_du DESC);

CREATE TABLE IF NOT EXISTS public.ent_cg_note_version (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    titre TEXT NOT NULL CHECK (length(btrim(titre)) BETWEEN 3 AND 120),
    contenu TEXT NOT NULL CHECK (length(btrim(contenu)) BETWEEN 1 AND 2000),
    date_effet DATE NOT NULL,
    cle TEXT CHECK (cle IS NULL OR cle ~ '^[a-z0-9_]{3,80}$'),
    publiee_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    publiee_le TIMESTAMPTZ NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_note_version_etab_id_uq UNIQUE (etablissement_id, id)
);

CREATE OR REPLACE FUNCTION public.ent_trg_cg_reglementation_ajout_seul() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'réglementation comptable : ajout seul (fixer une valeur postérieure)';
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_parametre_ajout_seul ON public.ent_cg_parametre;
CREATE TRIGGER ent_cg_parametre_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_parametre
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_reglementation_ajout_seul();
DROP TRIGGER IF EXISTS ent_cg_note_version_ajout_seul ON public.ent_cg_note_version;
CREATE TRIGGER ent_cg_note_version_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_note_version
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_reglementation_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_cg_parametre', 'ent_cg_note_version']);
