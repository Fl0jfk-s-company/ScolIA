-- Socle 39, lot ST7 : une seule règle pour « l'élève est-il en stage ce jour-là ? », lue par l'appel et par
-- l'emploi du temps (R-SG1 : jamais sans convention entièrement signée).

CREATE OR REPLACE FUNCTION ent_stage_jour_hors_lycee(p_etab UUID, p_stage UUID, p_jour DATE)
RETURNS BOOLEAN LANGUAGE sql STABLE SET search_path = pg_catalog, public, pg_temp AS $$
    SELECT EXISTS (
    SELECT 1
      FROM public.ent_stage st
     WHERE st.etablissement_id = p_etab AND st.id = p_stage
       -- Un stage interrompu ou rompu reste un stage les jours que ses arrêts ne couvrent pas.
       AND (st.etat IN ('signe', 'en_cours', 'termine', 'evalue', 'clos')
            OR (st.etat IN ('interrompu', 'rompu') AND EXISTS (SELECT 1 FROM public.ent_stage_arret r
                 WHERE r.etablissement_id = p_etab AND r.stage_id = st.id)))
       AND NOT EXISTS (SELECT 1 FROM public.ent_stage_arret r
                        WHERE r.etablissement_id = p_etab AND r.stage_id = st.id
                          AND r.du <= p_jour AND (r.au IS NULL OR r.au >= p_jour))
       AND NOT EXISTS (SELECT 1 FROM public.ent_stage_jour_lycee y
                        WHERE y.etablissement_id = p_etab AND y.stage_id = st.id AND y.jour = p_jour)
       -- Mobilité (ST9) : tant qu'une pièce manque et que le départ n'est pas enregistré, l'élève est attendu au lycée.
       AND NOT EXISTS (SELECT 1 FROM public.ent_stage_mobilite mo
                        WHERE mo.etablissement_id = p_etab AND mo.stage_id = st.id AND mo.retiree_le IS NULL
                          AND mo.depart_le IS NULL
                          AND EXISTS (SELECT 1 FROM public.ent_stage_mobilite_manquants(p_etab, st.id)))
       AND st.du <= p_jour AND st.au >= p_jour
       AND EXISTS (SELECT 1 FROM public.ent_stage_convention k
                    WHERE k.etablissement_id = p_etab AND k.stage_id = st.id AND k.etat = 'signee')
       AND CASE
             WHEN EXISTS (SELECT 1 FROM public.ent_stage_horaire_exception x
                           WHERE x.etablissement_id = p_etab AND x.stage_id = st.id AND x.jour = p_jour)
             THEN EXISTS (SELECT 1 FROM public.ent_stage_horaire_exception x
                           WHERE x.etablissement_id = p_etab AND x.stage_id = st.id AND x.jour = p_jour
                             AND x.debut_min IS NOT NULL)
             WHEN EXISTS (SELECT 1 FROM public.ent_stage_horaire_type h
                           WHERE h.etablissement_id = p_etab AND h.stage_id = st.id)
             THEN EXISTS (SELECT 1 FROM public.ent_stage_horaire_type h
                           WHERE h.etablissement_id = p_etab AND h.stage_id = st.id
                             AND h.jour_semaine = EXTRACT(ISODOW FROM p_jour))
             ELSE true
           END)
$$;

CREATE OR REPLACE FUNCTION ent_eleve_en_stage(p_etab UUID, p_eleve UUID, p_jour DATE)
RETURNS BOOLEAN LANGUAGE sql STABLE SET search_path = pg_catalog, public, pg_temp AS $$
    SELECT EXISTS (SELECT 1 FROM public.ent_convention_stage v
                    WHERE v.etablissement_id = p_etab AND v.eleve_id = p_eleve AND v.statut = 'declaree'
                      AND v.debut <= p_jour AND v.fin >= p_jour)
        OR EXISTS (SELECT 1 FROM public.ent_stage st
                    WHERE st.etablissement_id = p_etab AND st.eleve_id = p_eleve
                      AND st.du <= p_jour AND st.au >= p_jour
                      AND public.ent_stage_jour_hors_lycee(p_etab, st.id, p_jour))
$$;
