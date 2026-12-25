-- 3006 — Socle 50 (premier degré), lot E50-4 : journal des exports ONDE.
-- Réf. : docs/socles/50_PREMIER_DEGRE.md §3 (E50-4). Additive et rejouable. Règle 38 : fin de tableau ; RLS par
-- `ent_rls_poser` ; fonctions avec `SET search_path` ; aucun JSON (D-036).
-- Le journal ne garde ni le fichier ni aucune identité : qui, quand, quelle nature, quelle période, combien de lignes
-- et d'anomalies. Ajout seul.

CREATE TABLE IF NOT EXISTS public.ent_ecole_onde_export (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    site_id           UUID NOT NULL,
    nature            TEXT NOT NULL,
    du                DATE NOT NULL,
    au                DATE NOT NULL,
    nb_lignes         INTEGER NOT NULL,
    nb_anomalies      INTEGER NOT NULL,
    par_user_id       UUID NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ecole_onde_nature_chk CHECK (nature IN ('effectifs', 'admissions', 'radiations')),
    CONSTRAINT ent_ecole_onde_periode_chk CHECK (au >= du),
    CONSTRAINT ent_ecole_onde_nb_chk CHECK (nb_lignes >= 0 AND nb_anomalies >= 0),
    CONSTRAINT ent_ecole_onde_site_fk FOREIGN KEY (etablissement_id, site_id)
        REFERENCES public.ent_site (etablissement_id, id) ON DELETE RESTRICT
);

CREATE OR REPLACE FUNCTION public.ent_trg_ecole_onde_export_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION 'journal des exports ONDE : ajout seul' USING ERRCODE = 'check_violation';
END
$$;
DROP TRIGGER IF EXISTS ent_ecole_onde_export_seul ON public.ent_ecole_onde_export;
CREATE TRIGGER ent_ecole_onde_export_seul BEFORE UPDATE OR DELETE ON public.ent_ecole_onde_export
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_ecole_onde_export_seul();
DROP TRIGGER IF EXISTS ent_ecole_onde_export_sans_truncate ON public.ent_ecole_onde_export;
CREATE TRIGGER ent_ecole_onde_export_sans_truncate BEFORE TRUNCATE ON public.ent_ecole_onde_export
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_ecole_onde_export_seul();

SELECT ent_rls_poser(ARRAY['ent_ecole_onde_export']);
