-- 3038 — Socle 51, lot PBA13 : indicateurs OFFICIELS publiés (InserJeunes, etc.), enregistrés tels que publiés avec leur source et
-- leur millésime, AFFICHÉS et jamais recalculés (R-PBA34). En ajout seul : une nouvelle publication s'ajoute.
-- Aucune colonne JSON ni tableau ; additive et rejouable ; les fonctions fixent leur `search_path`.

CREATE TABLE IF NOT EXISTS public.ent_indicateur_publie (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    code TEXT NOT NULL CHECK (char_length(btrim(code)) BETWEEN 1 AND 60),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 200),
    valeur NUMERIC(9,2) NOT NULL,
    unite TEXT NOT NULL CHECK (unite IN ('pourcentage', 'nombre')),
    millesime TEXT NOT NULL CHECK (char_length(btrim(millesime)) BETWEEN 1 AND 20),
    source_url TEXT NOT NULL CHECK (source_url ~ '^https://' AND char_length(source_url) <= 500),
    releve_le DATE NOT NULL,
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_indicateur_publie_pct_chk CHECK (unite <> 'pourcentage' OR valeur BETWEEN 0 AND 100)
);
CREATE INDEX IF NOT EXISTS ent_indicateur_publie_idx ON public.ent_indicateur_publie (etablissement_id, code, millesime, releve_le DESC);

CREATE OR REPLACE FUNCTION public.ent_trg_indicateur_publie_ajout_seul() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION '% est en ajout seul (% interdit)', TG_TABLE_NAME, TG_OP;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_indicateur_publie_ajout_seul ON public.ent_indicateur_publie;
CREATE TRIGGER ent_indicateur_publie_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_indicateur_publie
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_indicateur_publie_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_indicateur_publie']);
