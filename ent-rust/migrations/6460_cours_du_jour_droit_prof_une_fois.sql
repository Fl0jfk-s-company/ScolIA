-- Périmètre « cours du jour » : le droit du professeur sur le cours est évalué UNE fois par cours, et non une fois par
-- ligne d'affectation.
--
-- Constat (mesuré sur le jeu de démonstration : 248 cours, 986 affectations, 1 professeur) : dans la définition
-- précédente, `ent_prof_sur_cours` était un filtre de la jointure cours × affectation. Le plan en boucle imbriquée
-- (affectations en externe) ré-évaluait donc ce filtre pour chaque couple (affectation, cours de la classe), soit
-- ~6 400 appels d'une fonction qui interroge elle-même `ent_service_enseignement` et `ent_edt_creneau` : 245 ms par
-- appel de `eleves_suivis_par_prof`, rejoué à CHAQUE saisie de notes (profil de champs) et à chaque liste d'élèves.
-- Ici le droit est calculé dans une sous-requête non corrélée (un tour par cours ; `p_cours` la restreint à un seul
-- cours quand il est donné), puis `c.id IN (…)` : 16 ms au lieu de 245 ms, mêmes lignes.
--
-- Sémantique inchangée : même fonction, même signature, mêmes colonnes. Vérifié par différence ensembliste avec
-- l'ancienne définition sur tous les professeurs du jeu (266 services), 3 jours de référence, `p_saisie` vrai et faux,
-- avec et sans `p_cours` : 0 écart sur 38 334 lignes. Corps toujours inlinable (aucune clause `SET`, relations
-- qualifiées `public.` : garde `garde_search_path`, T1). Aucune table, aucune donnée touchée.
CREATE OR REPLACE FUNCTION public.ent_public_cours_jour(p_etab uuid, p_jour date, p_cours uuid DEFAULT NULL::uuid, p_prof uuid DEFAULT NULL::uuid, p_eleve uuid DEFAULT NULL::uuid, p_saisie boolean DEFAULT false)
 RETURNS TABLE(cours_id uuid, eleve_id uuid)
 LANGUAGE sql
 STABLE
AS $function$
    SELECT DISTINCT x.cours_id, x.eleve_id
      FROM (
        SELECT c.id AS cours_id, a.eleve_id
          FROM public.ent_cours c
          JOIN public.ent_annee_scolaire y ON y.id = c.annee_id AND y.etablissement_id = c.etablissement_id
          JOIN public.ent_affectation a
            ON a.etablissement_id = c.etablissement_id AND a.annee_id = c.annee_id
           AND ((c.classe_id IS NOT NULL AND a.classe_id = c.classe_id)
             OR (c.groupe_id IS NOT NULL AND a.groupe_id = c.groupe_id))
         WHERE c.etablissement_id = p_etab
           AND (p_cours IS NULL OR c.id = p_cours)
           AND (p_prof IS NULL OR c.id IN (SELECT cp.id FROM public.ent_cours cp
                                            WHERE cp.etablissement_id = p_etab AND (p_cours IS NULL OR cp.id = p_cours)
                                              AND public.ent_prof_sur_cours(p_etab, cp.id, p_prof, p_jour, p_saisie)))
           AND (p_eleve IS NULL OR a.eleve_id = p_eleve)
           AND y.date_debut <= p_jour AND y.date_fin >= p_jour
           AND c.ouvert_le <= p_jour AND (c.ferme_le IS NULL OR c.ferme_le >= p_jour)
           AND (p_cours IS NOT NULL OR NOT (c.source = 'reprise' AND c.a_verifier))
           AND a.date_debut <= p_jour AND (a.date_fin IS NULL OR a.date_fin >= p_jour)
        UNION
        SELECT c.id, m.eleve_id
          FROM public.ent_cours_membre m
          JOIN public.ent_cours c ON c.id = m.cours_id AND c.etablissement_id = m.etablissement_id
          JOIN public.ent_annee_scolaire y ON y.id = c.annee_id AND y.etablissement_id = c.etablissement_id
         WHERE m.etablissement_id = p_etab AND m.nature = 'inclusion' AND m.annulee_le IS NULL
           AND (p_cours IS NULL OR c.id = p_cours)
           AND (p_prof IS NULL OR c.id IN (SELECT cp.id FROM public.ent_cours cp
                                            WHERE cp.etablissement_id = p_etab AND (p_cours IS NULL OR cp.id = p_cours)
                                              AND public.ent_prof_sur_cours(p_etab, cp.id, p_prof, p_jour, p_saisie)))
           AND (p_eleve IS NULL OR m.eleve_id = p_eleve)
           AND y.date_debut <= p_jour AND y.date_fin >= p_jour
           AND c.ouvert_le <= p_jour AND (c.ferme_le IS NULL OR c.ferme_le >= p_jour)
           AND (p_cours IS NOT NULL OR NOT (c.source = 'reprise' AND c.a_verifier))
           AND m.du <= p_jour AND (m.au IS NULL OR m.au >= p_jour)
      ) x
      JOIN public.ent_eleve e ON e.id = x.eleve_id AND e.etablissement_id = p_etab
     WHERE (e.date_sortie IS NULL OR e.date_sortie > p_jour)
       AND NOT EXISTS (
            SELECT 1 FROM public.ent_cours_membre ex
             WHERE ex.etablissement_id = p_etab AND ex.cours_id = x.cours_id AND ex.eleve_id = x.eleve_id
               AND ex.nature = 'exclusion' AND ex.annulee_le IS NULL
               AND ex.du <= p_jour AND (ex.au IS NULL OR ex.au >= p_jour))
$function$;
