-- 2557 — Socle 27, palier G6d : branchement du gel du socle 13 (D7) sur le gel du socle 27 (R-RG19).
-- `ent_dis_eleve_gele` est la garde unique lue par la tâche d'effacement des sanctions et par les purges de la
-- discipline. Elle répond désormais « gelé » aussi quand le moteur de conservation (27) porte un gel ouvert sur
-- l'élève (demande de droit ouverte, contentieux, signalement) : aucune sanction ne s'efface pendant qu'une demande
-- de droit concerne l'élève. Numéro hors de l'ordre de la conception (2556 : `rgp_demande_sujet`). Même signature,
-- même `search_path`, relations qualifiées ; aucune table créée.
CREATE OR REPLACE FUNCTION public.ent_dis_eleve_gele(p_etab uuid, p_eleve uuid) RETURNS boolean
LANGUAGE sql STABLE
SET search_path = pg_catalog, public, pg_temp
AS $$ SELECT EXISTS (SELECT 1 FROM public.ent_dis_gel g
                      WHERE g.etablissement_id = p_etab AND g.eleve_id = p_eleve AND g.leve_le IS NULL)
          OR EXISTS (SELECT 1 FROM public.cons_gel c
                      WHERE c.etablissement_id = p_etab AND c.objet_type = 'eleve' AND c.objet_id = p_eleve
                        AND c.leve_le IS NULL) $$;
