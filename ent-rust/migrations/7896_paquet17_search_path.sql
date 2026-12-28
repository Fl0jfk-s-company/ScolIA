-- Paquet 17 : fonction créée par un de ses lots sans chemin de recherche conforme (règle T1, garde_search_path).
-- Rejouable ; aucun corps de fonction n'est modifié.
ALTER FUNCTION public.ent_asd_export_trace_garde() SET search_path = pg_catalog, public, pg_temp;
