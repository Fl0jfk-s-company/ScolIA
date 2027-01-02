-- Les gestes faits par le passage automatique (paquet 32) n'ont pas d'auteur : colonne vide = « automatique ». Nommer un porteur du
-- droit accuserait quelqu'un d'un geste qu'il n'a pas fait (paie, bourses).
ALTER TABLE public.brs_echeance ALTER COLUMN genere_par DROP NOT NULL;
ALTER TABLE public.ent_ori_suivi ALTER COLUMN ouvert_par DROP NOT NULL;
ALTER TABLE public.ent_rh_periode ALTER COLUMN ouverte_par_user_id DROP NOT NULL;
ALTER TABLE public.ent_rh_variable ALTER COLUMN cree_par_user_id DROP NOT NULL;
ALTER TABLE public.ent_rh_journal ALTER COLUMN acteur_user_id DROP NOT NULL;

COMMENT ON COLUMN public.brs_echeance.genere_par IS 'vide : échéances préparées automatiquement';
COMMENT ON COLUMN public.ent_ori_suivi.ouvert_par IS 'vide : suivi ouvert automatiquement';
COMMENT ON COLUMN public.ent_rh_periode.ouverte_par_user_id IS 'vide : période ouverte automatiquement';
COMMENT ON COLUMN public.ent_rh_variable.cree_par_user_id IS 'vide : variable reprise automatiquement';
COMMENT ON COLUMN public.ent_rh_journal.acteur_user_id IS 'vide : geste automatique (détail « automatique »)';
