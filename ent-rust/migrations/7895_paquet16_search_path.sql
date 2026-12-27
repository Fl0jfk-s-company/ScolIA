-- Paquet 16 : fonctions créées ou redéfinies par ses lots sans chemin de recherche figé (règle T1, garde_search_path).
-- Rejouable ; aucun corps de fonction n'est modifié.
ALTER FUNCTION public.ent_doc_document_garde() SET search_path = pg_catalog, public, pg_temp;
ALTER FUNCTION public.ent_doc_donnee_ajout_seul() SET search_path = pg_catalog, public, pg_temp;
ALTER FUNCTION public.ent_materiel_resa_annulee() SET search_path = pg_catalog, public, pg_temp;
ALTER FUNCTION public.ent_materiel_resa_conflits() SET search_path = pg_catalog, public, pg_temp;
ALTER FUNCTION public.ent_materiel_sortie_garde() SET search_path = pg_catalog, public, pg_temp;
ALTER FUNCTION public.ent_trg_pil_export_ajout_seul() SET search_path = pg_catalog, public, pg_temp;
