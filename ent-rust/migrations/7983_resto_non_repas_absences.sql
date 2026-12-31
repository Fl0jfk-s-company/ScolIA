-- 7983 — Socle 40, RES-128 : les absences annoncées (socle 12) et les nuits d'internat annoncées retirent aussi les repas.
-- Reprend la vue de 7000 et ajoute les deux faits. Vue remplacée, rejouable.

CREATE OR REPLACE VIEW public.ent_repas_non_repas_v WITH (security_invoker = true) AS
SELECT n.etablissement_id, n.eleve_id, n.activite_id, n.jour, n.cause, n.source_socle
  FROM public.ent_repas_non_repas n
 WHERE n.annule_le IS NULL
UNION ALL
SELECT d.etablissement_id, d.eleve_id, d.activite_id, d.jour,
       CASE d.cause WHEN 'panier_fourni' THEN 'panier_famille' ELSE d.cause END,
       CASE d.source WHEN 'parent' THEN 'famille' ELSE 'etablissement' END
  FROM public.ent_eleve_dispense_repas d
 WHERE NOT d.annulee
UNION ALL
SELECT x.etablissement_id, x.eleve_id, a.id, x.jour, x.cause, x.source_socle
  FROM (
    -- Sortie scolaire ou voyage : le service dont l'heure (12 h 30 ou 19 h 30, heure locale) tombe dans la sortie.
    SELECT s.etablissement_id, sp.eleve_id, j::date AS jour, 'sortie_scolaire'::text AS cause,
           'sortie'::text AS source_socle, k.kind
      FROM public.ent_sortie s
      JOIN public.ent_sortie_participant sp ON sp.etablissement_id = s.etablissement_id AND sp.sortie_id = s.id
     CROSS JOIN LATERAL (SELECT COALESCE((SELECT p.fuseau FROM public.ent_etablissement_parametre p
                                           WHERE p.etablissement_id = s.etablissement_id), 'Europe/Paris') AS z) fz
     CROSS JOIN LATERAL generate_series((s.debut AT TIME ZONE fz.z)::date, (s.fin AT TIME ZONE fz.z)::date,
                                        interval '1 day') j
     CROSS JOIN (VALUES ('midi', TIME '12:30'), ('soir', TIME '19:30')) k(kind, heure)
     WHERE ((s.etat = 'prete' AND sp.etat IN ('inscrit', 'pret'))
         OR (s.etat = 'en_cours' AND sp.etat IN ('inscrit', 'pret', 'parti', 'rentre', 'remis', 'parti_seul_autorise'))
         OR (s.etat IN ('rentree', 'close') AND sp.etat IN ('parti', 'rentre', 'remis', 'parti_seul_autorise')))
       AND (s.debut AT TIME ZONE fz.z) <= j::date + k.heure
       AND (s.fin AT TIME ZONE fz.z) >= j::date + k.heure
    UNION ALL
    SELECT v.etablissement_id, v.eleve_id, j::date, 'stage', 'stage', k.kind
      FROM public.ent_convention_stage v
     CROSS JOIN LATERAL generate_series(v.debut, v.fin, interval '1 day') j
     CROSS JOIN (VALUES ('midi'), ('soir')) k(kind)
     WHERE v.statut IN ('declaree', 'cloturee')
       -- Un interne en stage rentre souvent dormir : son dîner reste prévu, le déjeuner seul est retiré.
       AND NOT (k.kind = 'soir' AND EXISTS (
             SELECT 1 FROM public.ent_eleve i
              WHERE i.etablissement_id = v.etablissement_id AND i.id = v.eleve_id
                AND lower(btrim(i.regime)) IN ('int', 'interne', 'i', 'internat')))
    UNION ALL
    SELECT g.etablissement_id, g.eleve_id, j::date, 'stage', 'stage', k.kind
      FROM public.ent_stage g
     CROSS JOIN LATERAL (SELECT COALESCE((SELECT p.fuseau FROM public.ent_etablissement_parametre p
                                           WHERE p.etablissement_id = g.etablissement_id), 'Europe/Paris') AS z) fz
     CROSS JOIN LATERAL (
            -- Le dernier arrêt non suivi d'une reprise borne le stage, même si le dossier est ensuite évalué ou clos.
            SELECT LEAST(g.au, COALESCE((SELECT CASE WHEN f.etat_apres IN ('interrompu', 'rompu')
                                                     THEN (f.a AT TIME ZONE fz.z)::date - 1 END
                                           FROM public.ent_stage_fait f
                                          WHERE f.etablissement_id = g.etablissement_id AND f.stage_id = g.id
                                            AND f.etat_apres IN ('interrompu', 'rompu', 'en_cours')
                                          ORDER BY f.a DESC LIMIT 1), g.au)) AS jusque) borne
     CROSS JOIN LATERAL generate_series(g.du, borne.jusque, interval '1 day') j
     CROSS JOIN (VALUES ('midi'), ('soir')) k(kind)
     WHERE g.etat IN ('signe', 'en_cours', 'interrompu', 'rompu', 'termine', 'evalue', 'clos')
       AND CASE
             WHEN EXISTS (SELECT 1 FROM public.ent_stage_horaire_exception x
                           WHERE x.etablissement_id = g.etablissement_id AND x.stage_id = g.id AND x.jour = j::date)
             THEN EXISTS (SELECT 1 FROM public.ent_stage_horaire_exception x
                           WHERE x.etablissement_id = g.etablissement_id AND x.stage_id = g.id AND x.jour = j::date
                             AND x.debut_min IS NOT NULL)
             WHEN EXISTS (SELECT 1 FROM public.ent_stage_horaire_type h
                           WHERE h.etablissement_id = g.etablissement_id AND h.stage_id = g.id)
             THEN EXISTS (SELECT 1 FROM public.ent_stage_horaire_type h
                           WHERE h.etablissement_id = g.etablissement_id AND h.stage_id = g.id
                             AND h.jour_semaine = EXTRACT(ISODOW FROM j)::int)
             ELSE true
           END
       AND NOT (k.kind = 'soir' AND EXISTS (
             SELECT 1 FROM public.ent_eleve i
              WHERE i.etablissement_id = g.etablissement_id AND i.id = g.eleve_id
                AND lower(btrim(i.regime)) IN ('int', 'interne', 'i', 'internat')))
    UNION ALL
    -- Exclusion sans présence (établissement, conservatoire, accès suspendu, ou de la demi-pension).
    SELECT e.etablissement_id, e.eleve_id, j::date, 'exclusion', 'discipline', k.kind
      FROM public.ent_dis_etat_attendu e
     CROSS JOIN LATERAL generate_series(e.debut, e.fin, interval '1 day') j
     CROSS JOIN (VALUES ('midi'), ('soir')) k(kind)
     WHERE e.annule_le IS NULL
       AND (e.etat IN ('exclu_etablissement', 'mesure_conservatoire', 'acces_suspendu')
            OR (e.etat = 'exclu_service' AND e.service = 'demi_pension'))
    UNION ALL
    -- RES-128 : absence annoncée par la famille (socle 12) AVANT la limite d'annulation du jour (9 h 30 à défaut) : le
    -- repas dont l'heure tombe dans l'absence n'est ni préparé ni compté.
    SELECT d.etablissement_id, d.eleve_id, j::date, 'absence_annoncee', 'absence', k.kind
      FROM public.ent_asd_situation d
     CROSS JOIN LATERAL generate_series(d.debut_jour, LEAST(d.fin_jour, d.debut_jour + 366), interval '1 day') j
     CROSS JOIN (VALUES ('midi', TIME '12:30'), ('soir', TIME '19:30')) k(kind, heure)
     CROSS JOIN LATERAL (SELECT COALESCE((SELECT p.fuseau FROM public.ent_etablissement_parametre p
                                           WHERE p.etablissement_id = d.etablissement_id), 'Europe/Paris') AS z) fz
     WHERE d.nature = 'declaration' AND d.etat IN ('active', 'close')
       AND d.source IN ('famille', 'eleve_majeur', 'accueil', 'vie_scolaire', 'messagerie', 'lien_nominatif')
       AND (j::date > d.debut_jour OR COALESCE(d.debut_heure, TIME '00:00') <= k.heure)
       AND (j::date < d.fin_jour OR COALESCE(d.fin_heure, TIME '23:59:59') >= k.heure)
       AND d.cree_le < (j::date + COALESCE((SELECT min(f.heure_limite_annulation)
                                               FROM public.ent_repas_formule f
                                               JOIN public.ent_repas_activite fa
                                                 ON fa.etablissement_id = f.etablissement_id AND fa.id = f.activite_id
                                              WHERE f.etablissement_id = d.etablissement_id AND fa.kind = k.kind), TIME '09:30')) AT TIME ZONE fz.z
    UNION ALL
    -- RES-128 : interne annoncé absent la nuit : pas de dîner ces soirs-là.
    SELECT b.etablissement_id, b.eleve_id, j::date, 'internat_absent', 'internat', 'soir'
      FROM public.ent_internat_absence b
     CROSS JOIN LATERAL generate_series(b.du_nuit, b.au_nuit, interval '1 day') j
     WHERE b.statut IN ('annoncee', 'acceptee', 'regularisee')
  ) x
  JOIN public.ent_repas_activite a ON a.etablissement_id = x.etablissement_id AND a.actif AND a.kind = x.kind
 WHERE NOT EXISTS (SELECT 1 FROM public.ent_repas_non_repas r
                    WHERE r.etablissement_id = x.etablissement_id AND r.eleve_id = x.eleve_id
                      AND r.activite_id = a.id AND r.jour = x.jour AND r.annule_par IS NOT NULL);
