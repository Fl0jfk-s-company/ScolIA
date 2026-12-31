-- Socle 32, lot ET3 — migration 8603 : espaces de **service**, d'**instance** et de **délégués** (`32_BUREAUTIQUE.md` §8).
-- Un « service » est une famille de fonctions des agents (vie scolaire, administration, santé…) : il n'y a pas de table
-- des services, l'ancrage porte donc la famille. Les membres sont calculés à la date (R-ET1, R-ET11), jamais recopiés.
-- La fonction des membres est reprise de 2644 avec deux branches de plus. Additif, rejouable.

ALTER TABLE ent_espace_ancrage ADD COLUMN IF NOT EXISTS service_famille TEXT;

ALTER TABLE ent_espace_ancrage DROP CONSTRAINT IF EXISTS ent_espace_ancrage_une_reference_chk;
ALTER TABLE ent_espace_ancrage ADD CONSTRAINT ent_espace_ancrage_une_reference_chk CHECK (
       (type = 'cours' AND cours_id IS NOT NULL AND num_nonnulls(groupe_id, classe_id, equipe_id, service_id, instance_id, sortie_id, personne_id, service_famille) = 0)
    OR (type = 'groupe' AND groupe_id IS NOT NULL AND num_nonnulls(cours_id, classe_id, equipe_id, service_id, instance_id, sortie_id, personne_id, service_famille) = 0)
    OR (type = 'classe' AND classe_id IS NOT NULL AND num_nonnulls(cours_id, groupe_id, equipe_id, service_id, instance_id, sortie_id, personne_id, service_famille) = 0)
    OR (type = 'equipe' AND equipe_id IS NOT NULL AND num_nonnulls(cours_id, groupe_id, classe_id, service_id, instance_id, sortie_id, personne_id, service_famille) = 0)
    OR (type = 'service' AND service_famille IN ('direction', 'enseignement', 'education', 'administration', 'sante_social',
            'accompagnement', 'service_agents', 'technique', 'intervention')
        AND num_nonnulls(cours_id, groupe_id, classe_id, equipe_id, service_id, instance_id, sortie_id, personne_id) = 0)
    OR (type IN ('instance', 'delegues') AND instance_id IS NOT NULL AND num_nonnulls(cours_id, groupe_id, classe_id, equipe_id, service_id, sortie_id, personne_id, service_famille) = 0)
    OR (type = 'sortie' AND sortie_id IS NOT NULL AND num_nonnulls(cours_id, groupe_id, classe_id, equipe_id, service_id, instance_id, personne_id, service_famille) = 0)
    OR (type = 'personne' AND personne_id IS NOT NULL AND num_nonnulls(cours_id, groupe_id, classe_id, equipe_id, service_id, instance_id, sortie_id, service_famille) = 0));

CREATE OR REPLACE FUNCTION ent_espace_membres_a(p_etab UUID, p_espace UUID, p_jour DATE)
RETURNS TABLE (personne_id UUID, role TEXT, origine TEXT)
LANGUAGE sql STABLE SET search_path = pg_catalog, public, pg_temp AS $$
    WITH e AS (
        SELECT x.id, x.type, x.etat, x.parent_espace_id, x.ouvert_eleves_le, x.contributions_eleves_ouvertes,
               -- Un espace de groupe (lot ET3) a pour animateurs les professeurs du cours de son espace parent.
               COALESCE(a.cours_id, CASE WHEN x.type = 'groupe' THEN pa.cours_id END) AS cours_id,
               a.classe_id, a.equipe_id, a.service_famille, a.instance_id, y.date_fin AS fin_annee,
               -- Un espace archivé garde les membres de l'année : le calcul ne dépasse jamais la fin de l'année.
               CASE WHEN y.date_fin IS NOT NULL AND p_jour > y.date_fin THEN y.date_fin ELSE p_jour END AS jour_calcul
          FROM ent_espace x
          LEFT JOIN ent_espace_ancrage a ON a.etablissement_id = x.etablissement_id AND a.espace_id = x.id AND a.type IN ('cours', 'classe', 'equipe', 'service', 'instance', 'delegues')
          LEFT JOIN ent_espace_ancrage pa ON pa.etablissement_id = x.etablissement_id AND pa.espace_id = x.parent_espace_id AND pa.type = 'cours'
          LEFT JOIN ent_annee_scolaire y ON y.id = x.annee_id AND y.etablissement_id = x.etablissement_id
         WHERE x.etablissement_id = p_etab AND x.id = p_espace AND x.etat <> 'efface'
    ),
    profs AS (
        SELECT pe.id AS personne_id,
               CASE i.nature WHEN 'assistant' THEN 'contributeur' ELSE 'animateur' END AS role
          FROM e
          JOIN ent_service_enseignement s ON s.etablissement_id = p_etab AND s.cours_id = e.cours_id AND s.etat IN ('ouvert', 'clos')
          JOIN ent_service_intervenant i ON i.etablissement_id = p_etab AND i.service_id = s.id AND i.annule_le IS NULL
           AND i.nature IN ('titulaire', 'co_enseignant', 'suppleant', 'intervenant', 'assistant')
           AND i.du <= e.jour_calcul AND (i.au IS NULL OR i.au >= e.jour_calcul)
          JOIN ent_agent ag ON ag.etablissement_id = p_etab AND ag.id = i.agent_id
          JOIN ent_personne pe ON pe.etablissement_id = p_etab AND pe.id = ag.personne_id AND pe.fusionnee_dans IS NULL
         WHERE e.type IN ('cours', 'groupe')
        UNION ALL
        -- Repli (comme `ent_prof_sur_cours`) : un service sans aucune intervention garde son titulaire de compte.
        SELECT pe.id, 'animateur'
          FROM e
          JOIN ent_service_enseignement s ON s.etablissement_id = p_etab AND s.cours_id = e.cours_id AND s.etat IN ('ouvert', 'clos')
          JOIN ent_personne pe ON pe.etablissement_id = p_etab AND pe.user_id = s.prof_user_id AND pe.fusionnee_dans IS NULL
         WHERE e.type IN ('cours', 'groupe')
           AND NOT EXISTS (SELECT 1 FROM ent_service_intervenant z WHERE z.etablissement_id = p_etab AND z.service_id = s.id)
    ),
    -- Lot ET3b : espace de classe = professeur principal animateur, autres professeurs de la classe contributeurs.
    profs_classe AS (
        SELECT pe.id AS personne_id, CASE WHEN s.professeur_principal THEN 'animateur' ELSE 'contributeur' END AS role
          FROM e
          JOIN ent_service_enseignement s ON s.etablissement_id = p_etab AND s.classe_id = e.classe_id AND s.etat IN ('ouvert', 'clos')
          JOIN ent_personne pe ON pe.etablissement_id = p_etab AND pe.user_id = s.prof_user_id AND pe.fusionnee_dans IS NULL
         WHERE e.type = 'classe'
           -- Même repli que `profs` : dès qu'une intervention existe, ce sont ses dates qui font foi (un professeur parti sort).
           AND NOT EXISTS (SELECT 1 FROM ent_service_intervenant z WHERE z.etablissement_id = p_etab AND z.service_id = s.id)
        UNION ALL
        SELECT pe.id, CASE WHEN s.professeur_principal THEN 'animateur' ELSE 'contributeur' END
          FROM e
          JOIN ent_service_enseignement s ON s.etablissement_id = p_etab AND s.classe_id = e.classe_id AND s.etat IN ('ouvert', 'clos')
          JOIN ent_service_intervenant i ON i.etablissement_id = p_etab AND i.service_id = s.id AND i.annule_le IS NULL
           AND i.nature IN ('titulaire', 'co_enseignant', 'suppleant', 'intervenant')
           AND i.du <= e.jour_calcul AND (i.au IS NULL OR i.au >= e.jour_calcul)
          JOIN ent_agent ag ON ag.etablissement_id = p_etab AND ag.id = i.agent_id
          JOIN ent_personne pe ON pe.etablissement_id = p_etab AND pe.id = ag.personne_id AND pe.fusionnee_dans IS NULL
         WHERE e.type = 'classe'
    ),
    eleves_classe AS (
        SELECT pe.id AS personne_id,
               CASE WHEN e.contributions_eleves_ouvertes THEN 'contributeur' ELSE 'lecteur' END AS role
          FROM e
          JOIN ent_affectation af ON af.etablissement_id = p_etab AND af.classe_id = e.classe_id
           AND af.date_debut <= e.jour_calcul AND (af.date_fin IS NULL OR af.date_fin >= e.jour_calcul)
          -- Un élève sorti de l'établissement n'est plus membre, même si son affectation est restée ouverte (comme le public d'un cours).
          JOIN ent_eleve el ON el.etablissement_id = p_etab AND el.id = af.eleve_id
           AND (el.date_sortie IS NULL OR el.date_sortie > e.jour_calcul)
          JOIN ent_personne pe ON pe.etablissement_id = p_etab AND pe.eleve_id = af.eleve_id AND pe.fusionnee_dans IS NULL
         WHERE e.type = 'classe' AND e.etat IN ('ouvert', 'archive')
           AND e.ouvert_eleves_le IS NOT NULL AND e.ouvert_eleves_le <= p_jour
    ),
    -- Lot ET3b : espace d'équipe = coordinateurs animateurs, membres contributeurs ; jamais d'invité ni d'élève.
    membres_equipe AS (
        SELECT pe.id AS personne_id, CASE m.role_dans_equipe WHEN 'coordinateur' THEN 'animateur' ELSE 'contributeur' END AS role
          FROM e
          JOIN ent_equipe_membre m ON m.etablissement_id = p_etab AND m.equipe_id = e.equipe_id AND m.agent_id IS NOT NULL
           AND m.du <= e.jour_calcul AND (m.au IS NULL OR m.au >= e.jour_calcul)
          JOIN ent_agent ag ON ag.etablissement_id = p_etab AND ag.id = m.agent_id
          JOIN ent_personne pe ON pe.etablissement_id = p_etab AND pe.id = ag.personne_id AND pe.fusionnee_dans IS NULL
         WHERE e.type = 'equipe'
    ),
    -- Lot ET3 : espace de service = les agents dont une fonction en cours relève de la famille (contributeurs).
    membres_service AS (
        SELECT pe.id AS personne_id, 'contributeur'::text AS role
          FROM e
          JOIN ent_agent_fonction af ON af.etablissement_id = p_etab AND af.annule_le IS NULL
           AND af.du <= e.jour_calcul AND (af.au IS NULL OR af.au >= e.jour_calcul)
          JOIN ent_fonction fo ON fo.id = af.fonction_id AND fo.famille = e.service_famille
          JOIN ent_agent ag ON ag.etablissement_id = p_etab AND ag.id = af.agent_id
          JOIN ent_personne pe ON pe.etablissement_id = p_etab AND pe.id = ag.personne_id AND pe.fusionnee_dans IS NULL
         WHERE e.type = 'service'
    ),
    -- Espace d'instance ou de délégués = les titulaires d'un mandat en cours, agents et élèves (ni familles ni extérieurs).
    membres_instance AS (
        SELECT pe.id AS personne_id,
               CASE WHEN pe.eleve_id IS NULL OR e.type = 'delegues' THEN 'contributeur' ELSE 'lecteur' END AS role
          FROM e
          JOIN ent_mandat md ON md.etablissement_id = p_etab AND md.instance_id = e.instance_id
           AND md.du <= e.jour_calcul AND (md.clos_le IS NULL OR md.clos_le > e.jour_calcul)
           AND (md.au_prevu IS NULL OR md.au_prevu >= e.jour_calcul)
          JOIN ent_personne pe ON pe.etablissement_id = p_etab AND pe.id = md.personne_id AND pe.fusionnee_dans IS NULL
         WHERE e.type IN ('instance', 'delegues')
           AND (pe.eleve_id IS NOT NULL
                OR EXISTS (SELECT 1 FROM ent_agent g WHERE g.etablissement_id = p_etab AND g.personne_id = pe.id))
    ),
    eleves AS (
        SELECT pe.id AS personne_id,
               CASE WHEN e.contributions_eleves_ouvertes THEN 'contributeur' ELSE 'lecteur' END AS role
          FROM e
          JOIN LATERAL ent_public_cours_jour(p_etab, e.jour_calcul, e.cours_id) pc ON true
          JOIN ent_personne pe ON pe.etablissement_id = p_etab AND pe.eleve_id = pc.eleve_id AND pe.fusionnee_dans IS NULL
         -- Sans cours ancré, aucun élève (la fonction du socle 5 lit « aucun cours » comme « tous les cours »).
         WHERE e.type = 'cours' AND e.cours_id IS NOT NULL AND e.etat IN ('ouvert', 'archive')
           AND e.ouvert_eleves_le IS NOT NULL AND e.ouvert_eleves_le <= p_jour
    ),
    calcules AS (
        SELECT personne_id, role FROM profs
        UNION
        SELECT personne_id, role FROM eleves
        UNION
        SELECT personne_id, role FROM eleves_classe
        UNION
        SELECT personne_id, role FROM membres_equipe
        UNION
        SELECT personne_id, role FROM membres_service
        UNION
        SELECT personne_id, role FROM membres_instance
    ),
    -- Une même personne ne figure qu'une fois, avec le rôle le plus fort.
    calcules_u AS (
        SELECT personne_id,
               CASE WHEN bool_or(role = 'animateur') THEN 'animateur' WHEN bool_or(role = 'contributeur') THEN 'contributeur' ELSE 'lecteur' END AS role
          FROM (SELECT personne_id, role FROM calcules
                UNION ALL SELECT personne_id, role FROM profs_classe) t
         GROUP BY personne_id
    ),
    sans_exclus AS (
        SELECT c.personne_id, c.role, 'calculee'::text AS origine
          FROM calcules_u c
         WHERE NOT EXISTS (
                SELECT 1 FROM ent_espace_membre_exclu x
                 WHERE x.etablissement_id = p_etab AND x.espace_id = p_espace AND x.personne_id = c.personne_id
                   AND x.debut <= p_jour AND (x.fin IS NULL OR x.fin >= p_jour))
    ),
    ajoutes AS (
        SELECT m.personne_id, m.role, 'ajoutee'::text AS origine
          FROM e
          JOIN ent_espace_membre_ajoute m ON m.etablissement_id = p_etab AND m.espace_id = e.id AND m.retire_le IS NULL
           AND m.debut <= p_jour AND (m.fin IS NULL OR m.fin >= p_jour)
          LEFT JOIN ent_personne pe ON pe.etablissement_id = p_etab AND pe.id = m.personne_id
         -- Un élève n'est dans un espace de groupe que tant qu'il est membre de l'espace de cours parent à la date (CET-01) :
         -- public du cours et non exclu du parent, ou ajouté nominativement au parent.
         WHERE e.type <> 'groupe' OR pe.eleve_id IS NULL
            OR EXISTS (
                SELECT 1 FROM ent_espace_membre_ajoute mp
                 WHERE mp.etablissement_id = p_etab AND mp.espace_id = e.parent_espace_id AND mp.personne_id = m.personne_id
                   AND mp.retire_le IS NULL AND mp.debut <= p_jour AND (mp.fin IS NULL OR mp.fin >= p_jour))
            OR (e.cours_id IS NOT NULL
                AND EXISTS (SELECT 1 FROM ent_public_cours_jour(p_etab, e.jour_calcul, e.cours_id, NULL, pe.eleve_id))
                AND NOT EXISTS (
                    SELECT 1 FROM ent_espace_membre_exclu xp
                     WHERE xp.etablissement_id = p_etab AND xp.espace_id = e.parent_espace_id AND xp.personne_id = m.personne_id
                       AND xp.debut <= p_jour AND (xp.fin IS NULL OR xp.fin >= p_jour)))
    )
    SELECT s.personne_id, s.role, s.origine FROM sans_exclus s
    UNION ALL
    SELECT a.personne_id, a.role, a.origine FROM ajoutes a
$$;
