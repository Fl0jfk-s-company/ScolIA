-- 3007 — Socle 50 (premier degré), lot E50-5 : enseignants d'une classe (titulaire, remplaçant, décloisonnement,
-- décharge, ATSEM). Réf. : docs/socles/50_PREMIER_DEGRE.md §3 (E50-5). Additive et rejouable. Règle 38 : fin de
-- tableau ; RLS par `ent_rls_poser` ; fonctions avec `SET search_path` ; aucun JSON (D-036).
-- Sert de portée « ma classe » à l'appel, au cahier journal et au livret. Ne touche pas aux missions du socle 6.

CREATE TABLE IF NOT EXISTS public.ent_ecole_classe_equipe (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    classe_id         UUID NOT NULL,
    user_id           UUID NOT NULL,
    fonction          TEXT NOT NULL,
    du                DATE NOT NULL,
    au                DATE,
    pose_par          UUID NOT NULL,
    annule_le         TIMESTAMPTZ,
    annule_par        UUID,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ecole_equipe_fonction_chk CHECK (
        fonction IN ('titulaire', 'remplacant', 'decloisonne', 'decharge', 'atsem')),
    CONSTRAINT ent_ecole_equipe_dates_chk CHECK (au IS NULL OR au >= du),
    CONSTRAINT ent_ecole_equipe_annul_chk CHECK ((annule_le IS NULL) = (annule_par IS NULL)),
    CONSTRAINT ent_ecole_equipe_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ecole_equipe_classe_fk FOREIGN KEY (etablissement_id, classe_id)
        REFERENCES public.ent_classe (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_ecole_equipe_user_idx
    ON public.ent_ecole_classe_equipe (etablissement_id, user_id, classe_id);

-- Une ligne ne se supprime pas ; seule l'annulation (et la date de fin) change.
CREATE OR REPLACE FUNCTION public.ent_trg_ecole_equipe_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'équipe de classe : une ligne ne se supprime pas (annuler)' USING ERRCODE = 'check_violation';
    END IF;
    IF (NEW.id, NEW.etablissement_id, NEW.classe_id, NEW.user_id, NEW.fonction, NEW.du, NEW.pose_par, NEW.cree_le)
       IS DISTINCT FROM (OLD.id, OLD.etablissement_id, OLD.classe_id, OLD.user_id, OLD.fonction, OLD.du, OLD.pose_par, OLD.cree_le) THEN
        RAISE EXCEPTION 'équipe de classe : seules la fin et l''annulation changent' USING ERRCODE = 'check_violation';
    END IF;
    IF OLD.annule_le IS NOT NULL AND (NEW.annule_le IS DISTINCT FROM OLD.annule_le OR NEW.au IS DISTINCT FROM OLD.au) THEN
        RAISE EXCEPTION 'équipe de classe : une annulation ne se défait pas' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END
$$;
DROP TRIGGER IF EXISTS ent_ecole_equipe_garde ON public.ent_ecole_classe_equipe;
CREATE TRIGGER ent_ecole_equipe_garde BEFORE UPDATE OR DELETE ON public.ent_ecole_classe_equipe
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_ecole_equipe_garde();

SELECT ent_rls_poser(ARRAY['ent_ecole_classe_equipe']);
