-- 2810 — Voyage, stage, exclusion : les repas sortent tout seuls du compte (audit EQ035).
-- La vue unique des non-repas ajoute ce que disent les sources, CALCULÉ à la lecture : une annulation ou un
-- raccourcissement rend les repas sans rien avoir à défaire. Un repas rétabli à la main (ligne annulée par une
-- personne, pour ce jour et ce service) n'est plus jamais retiré tout seul. Aucun motif, aucune donnée nouvelle.
-- Additive et rejouable : après 2804, qu'elle complète.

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
    -- Exclusion sans présence (établissement, conservatoire, accès suspendu, ou de la demi-pension).
    SELECT e.etablissement_id, e.eleve_id, j::date, 'exclusion', 'discipline', k.kind
      FROM public.ent_dis_etat_attendu e
     CROSS JOIN LATERAL generate_series(e.debut, e.fin, interval '1 day') j
     CROSS JOIN (VALUES ('midi'), ('soir')) k(kind)
     WHERE e.annule_le IS NULL
       AND (e.etat IN ('exclu_etablissement', 'mesure_conservatoire', 'acces_suspendu')
            OR (e.etat = 'exclu_service' AND e.service = 'demi_pension'))
  ) x
  JOIN public.ent_repas_activite a ON a.etablissement_id = x.etablissement_id AND a.actif AND a.kind = x.kind
 WHERE NOT EXISTS (SELECT 1 FROM public.ent_repas_non_repas r
                    WHERE r.etablissement_id = x.etablissement_id AND r.eleve_id = x.eleve_id
                      AND r.activite_id = a.id AND r.jour = x.jour AND r.annule_par IS NOT NULL);
