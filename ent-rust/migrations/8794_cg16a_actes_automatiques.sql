-- Socle 48, CG16a : un sceau posé par la tâche automatique ne nomme personne. L'auteur vide veut dire « automatique ».
ALTER TABLE public.ent_cg_geste ALTER COLUMN acteur_user_id DROP NOT NULL;
ALTER TABLE public.ent_cg_sceau ALTER COLUMN scelle_par_user_id DROP NOT NULL;
