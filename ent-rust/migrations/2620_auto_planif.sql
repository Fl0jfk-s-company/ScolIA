-- Socle 31, lot AU1 : registre des passages des tâches de fond. Table de **plateforme** (aucune donnée d'établissement,
-- aucune donnée personnelle) : une ligne par passage d'une tâche déclarée dans le code. Ajout seul.

CREATE TABLE IF NOT EXISTS public.ent_plateforme_tache_passage (
    id UUID PRIMARY KEY,
    tache_code TEXT NOT NULL CHECK (tache_code ~ '^[a-z][a-z0-9_.]{2,63}$'),
    debut TIMESTAMPTZ NOT NULL,
    fin TIMESTAMPTZ NOT NULL,
    resultat TEXT NOT NULL CHECK (resultat IN ('succes', 'echec', 'saute_verrou', 'saute_gel', 'saute_restauration')),
    objets_traites INTEGER NOT NULL DEFAULT 0 CHECK (objets_traites >= 0),
    erreur_code TEXT CHECK (erreur_code IS NULL OR length(erreur_code) <= 40),
    instance TEXT NOT NULL CHECK (length(instance) BETWEEN 1 AND 80),
    CONSTRAINT ent_plateforme_tache_passage_dates_chk CHECK (fin >= debut)
);
CREATE INDEX IF NOT EXISTS ent_plateforme_tache_passage_idx ON public.ent_plateforme_tache_passage (tache_code, debut DESC);

CREATE OR REPLACE FUNCTION public.ent_plateforme_tache_passage_fige() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;  -- la suppression reste permise : purge régulière (échecs 90 jours, reste 7 jours)
    END IF;
    RAISE EXCEPTION 'ent_plateforme_tache_passage : un passage enregistré ne se modifie pas' USING ERRCODE = '23514';
END;
$$;
DROP TRIGGER IF EXISTS ent_plateforme_tache_passage_fige_trg ON public.ent_plateforme_tache_passage;
CREATE TRIGGER ent_plateforme_tache_passage_fige_trg BEFORE UPDATE ON public.ent_plateforme_tache_passage
    FOR EACH ROW EXECUTE FUNCTION public.ent_plateforme_tache_passage_fige();
