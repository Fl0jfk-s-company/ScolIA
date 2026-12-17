-- Audit 2026-12-11 (passe 2), constat P2-1 : la majorité d'un élève était calculée de plusieurs façons.
-- 1. `ent_eleve_majorite_le` (migration 285) : un 29 février donne désormais le 1er MARS des années non bissextiles
--    (décision du coordinateur, 2026-12-11, par défaut et réversible ; alignée sur `documents_natures::est_majeur`).
-- 2. `ent_eleve_est_majeur(naissance, précision, statut, jour)` : forme booléenne de référence. Date inconnue, précision
--    autre que « jour » ou date contestée => FALSE (traité en mineur, « jamais de majorité sur un doute »).
-- Les requêtes qui calculaient `date_naissance + 18 ans` en brut passent par cette fonction.
CREATE OR REPLACE FUNCTION ent_eleve_majorite_le(p_naissance DATE, p_precision TEXT, p_statut TEXT) RETURNS DATE
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, public, pg_temp AS $$
    SELECT CASE
        WHEN p_naissance IS NULL OR coalesce(p_precision, 'jour') <> 'jour' OR coalesce(p_statut, 'declaree') = 'contestee'
            THEN NULL
        WHEN extract(month FROM p_naissance) = 2 AND extract(day FROM p_naissance) = 29
             AND extract(day FROM (make_date(extract(year FROM p_naissance)::int + 18, 3, 1) - 1)) <> 29
            THEN make_date(extract(year FROM p_naissance)::int + 18, 3, 1)
        ELSE (p_naissance + interval '18 years')::date
    END
$$;

CREATE OR REPLACE FUNCTION ent_eleve_est_majeur(p_naissance DATE, p_precision TEXT, p_statut TEXT, p_jour DATE) RETURNS BOOLEAN
LANGUAGE sql IMMUTABLE SET search_path = pg_catalog, public, pg_temp AS $$
    SELECT coalesce(ent_eleve_majorite_le(p_naissance, p_precision, p_statut) <= p_jour, false)
$$;

-- Pastilles attendues : la pastille « majeur » suit la règle unique (29 février = 1er mars ; date imprécise, contestée ou inconnue = pas majeur).
-- Corps identique à celui de 3200, sauf la clause « majeur » et les relations qualifiées `public.` (garde T1 : fonction inlinée, QUALIFIEES).
CREATE OR REPLACE FUNCTION ent_eleve_indicateurs_attendus(p_etab UUID, p_jour DATE, p_eleve UUID DEFAULT NULL)
RETURNS TABLE (eleve_id UUID, code TEXT, valeur_code TEXT, valeur_date DATE, du DATE)
LANGUAGE sql STABLE AS $$
    WITH j AS (SELECT coalesce(p_jour, ent_jour_etablissement(p_etab)) AS jour),
    annee AS (SELECT a.date_debut, a.date_fin FROM public.ent_annee_scolaire a
               WHERE a.etablissement_id = p_etab AND a.courante LIMIT 1),
    e AS (
        SELECT e.id, e.regime, e.redoublant, e.date_naissance, e.date_naissance_precision,
               e.date_naissance_statut, e.statut
          FROM public.ent_eleve e
         WHERE e.etablissement_id = p_etab AND e.fusionne_dans IS NULL AND (p_eleve IS NULL OR e.id = p_eleve)
    ),
    -- NULL = aucune scolarisation encore (ligne reprise) : traité comme « à venir », jamais comme « actif ».
    scolarises AS (SELECT * FROM e WHERE coalesce(e.statut, 'a_venir') IN ('scolarise', 'a_venir')),
    -- scolarisation en cours (la plus récente) : base de « nouvel arrivant » et « en cours d'année »
    en_cours AS (
        SELECT DISTINCT ON (s.eleve_id) s.eleve_id, s.date_entree, s.motif_entree
          FROM public.ent_eleve_scolarisation s
         WHERE s.etablissement_id = p_etab AND (p_eleve IS NULL OR s.eleve_id = p_eleve)
           AND s.date_entree <= (SELECT jour FROM j)
           AND (s.date_sortie IS NULL OR s.date_sortie > (SELECT jour FROM j))
         ORDER BY s.eleve_id, s.date_entree DESC
    )
    -- interne : régime « interne » (seul régime hébergé, R-IT1)
    SELECT s.id, 'interne'::text, s.regime, NULL::date,
           coalesce((SELECT p.date_debut FROM public.ent_eleve_periode p
                      WHERE p.etablissement_id = p_etab AND p.eleve_id = s.id AND p.kind = 'regime'
                        AND p.date_fin IS NULL), (SELECT jour FROM j))
      FROM scolarises s WHERE s.regime = 'interne'
    UNION ALL
    -- pai_actif : PAI actif et en cours (échéance = date de fin)
    SELECT s.id, 'pai_actif', NULL, p.date_fin, p.date_debut
      FROM scolarises s
      JOIN ent_eleve_pai_courant(p_etab, p_eleve, (SELECT jour FROM j)) p ON p.eleve_id = s.id
    UNION ALL
    -- protocole : un PAI en cours existe. NEUTRE : ni échéance, ni date, ni nature (la vie scolaire
    -- sait seulement qu'il faut s'adresser à l'infirmerie) ; `du` = jour du calcul.
    SELECT s.id, 'protocole', NULL, NULL, (SELECT jour FROM j)
      FROM scolarises s
     WHERE EXISTS (SELECT 1 FROM ent_eleve_pai_courant(p_etab, s.id, (SELECT jour FROM j)) p)
    UNION ALL
    -- sans_ine : aucun INE (déclaré, à vérifier, confirmé ou contesté) en vigueur
    SELECT s.id, 'sans_ine', NULL, NULL, (SELECT jour FROM j)
      FROM scolarises s
     WHERE NOT EXISTS (SELECT 1 FROM public.ent_eleve_identifiant i
                        WHERE i.etablissement_id = p_etab AND i.eleve_id = s.id AND i.systeme = 'INE'
                          AND i.valide_au IS NULL AND i.statut IN ('declare', 'a_verifier', 'confirme', 'conteste'))
    UNION ALL
    -- ine_conteste : un INE contesté en vigueur (souvent le signe d'un doublon)
    SELECT s.id, 'ine_conteste', NULL, NULL, (SELECT min(i.valide_du) FROM public.ent_eleve_identifiant i
                                              WHERE i.etablissement_id = p_etab AND i.eleve_id = s.id
                                                AND i.systeme = 'INE' AND i.valide_au IS NULL AND i.statut = 'conteste')
      FROM scolarises s
     WHERE EXISTS (SELECT 1 FROM public.ent_eleve_identifiant i
                    WHERE i.etablissement_id = p_etab AND i.eleve_id = s.id AND i.systeme = 'INE'
                      AND i.valide_au IS NULL AND i.statut = 'conteste')
    UNION ALL
    -- confidentialite_renforcee : mesure en vigueur (échéance = date de fin prévue)
    SELECT e.id, 'confidentialite_renforcee', NULL, c.au, c.du
      FROM e
      JOIN LATERAL (SELECT c.du, c.au FROM public.ent_eleve_confidentialite c
                     WHERE c.etablissement_id = p_etab AND c.eleve_id = e.id AND c.leve_le IS NULL
                       AND c.du <= (SELECT jour FROM j) AND (c.au IS NULL OR c.au > (SELECT jour FROM j))
                     ORDER BY c.du DESC LIMIT 1) c ON true
    UNION ALL
    -- majeur : 18 ans révolus à la date de naissance retenue, jamais sur une date contestée ou imprécise
    SELECT s.id, 'majeur', NULL, ent_eleve_majorite_le(s.date_naissance, s.date_naissance_precision, s.date_naissance_statut),
           ent_eleve_majorite_le(s.date_naissance, s.date_naissance_precision, s.date_naissance_statut)
      FROM scolarises s
     WHERE ent_eleve_est_majeur(s.date_naissance, s.date_naissance_precision, s.date_naissance_statut, (SELECT jour FROM j))
    UNION ALL
    -- majorite_proche : les 18 ans tombent dans les 30 prochains jours. UN BOOLÉEN : ni `valeur_date`
    -- ni `du` ne portent la date de majorité (elle livrerait la date de naissance) ; `du` = jour du calcul.
    -- Pas de pastille pour un élève émancipé (la majorité ne change plus rien pour lui).
    SELECT s.id, 'majorite_proche', NULL, NULL, (SELECT jour FROM j)
      FROM scolarises s
     WHERE ent_eleve_majorite_le(s.date_naissance, s.date_naissance_precision, s.date_naissance_statut) > (SELECT jour FROM j)
       AND ent_eleve_majorite_le(s.date_naissance, s.date_naissance_precision, s.date_naissance_statut) <= (SELECT jour FROM j) + 30
       AND NOT EXISTS (SELECT 1 FROM public.ent_eleve_capacite c
                        WHERE c.etablissement_id = p_etab AND c.eleve_id = s.id AND c.nature = 'emancipation'
                          AND c.levee_le IS NULL AND c.du <= (SELECT jour FROM j)
                          AND (c.au IS NULL OR c.au > (SELECT jour FROM j)))
    UNION ALL
    -- en_mobilite : période de mobilité en cours (échéance = retour prévu)
    SELECT s.id, 'en_mobilite', m.type, m.retour_prevu, m.du
      FROM scolarises s
      JOIN LATERAL (SELECT m.type, m.retour_prevu, m.du FROM public.ent_eleve_mobilite m
                     WHERE m.etablissement_id = p_etab AND m.eleve_id = s.id
                       AND m.du <= (SELECT jour FROM j) AND (m.au IS NULL OR m.au > (SELECT jour FROM j))
                     ORDER BY m.du DESC LIMIT 1) m ON true
    UNION ALL
    -- redoublant
    SELECT s.id, 'redoublant', NULL, NULL, (SELECT jour FROM j)
      FROM scolarises s WHERE s.redoublant
    UNION ALL
    -- nouvel_arrivant : entré depuis moins de 30 jours, ou première année dans l'établissement
    -- (aucune scolarisation antérieure et entrée dans l'année courante). Ni un passage interne, ni
    -- une reprise de données ne sont une arrivée. `du` = date d'entrée.
    SELECT s.id, 'nouvel_arrivant', NULL, NULL, o.date_entree
      FROM scolarises s JOIN en_cours o ON o.eleve_id = s.id
     WHERE o.motif_entree NOT IN ('passage_interne', 'reprise')
       AND (o.date_entree > (SELECT jour FROM j) - 30
            OR (NOT EXISTS (SELECT 1 FROM public.ent_eleve_scolarisation x
                             WHERE x.etablissement_id = p_etab AND x.eleve_id = s.id AND x.date_entree < o.date_entree)
                AND o.date_entree >= (SELECT date_debut FROM annee)))
    UNION ALL
    -- arrive_en_cours_annee : entrée après les deux premières semaines de l'année courante [H : seuil
    -- de 14 jours à valider avec le secrétariat]. `du` = date d'entrée.
    SELECT s.id, 'arrive_en_cours_annee', NULL, NULL, o.date_entree
      FROM scolarises s JOIN en_cours o ON o.eleve_id = s.id, annee a
     WHERE o.motif_entree NOT IN ('passage_interne', 'reprise')
       AND o.date_entree > a.date_debut + 14 AND o.date_entree <= a.date_fin
    UNION ALL
    -- modalite_particuliere : une modalité de scolarisation en cours. SANS DÉTAIL : ni code ni dates.
    SELECT s.id, 'modalite_particuliere', NULL, NULL, m.du
      FROM scolarises s
      JOIN LATERAL (SELECT min(m.du) AS du FROM public.ent_eleve_modalite m
                     WHERE m.etablissement_id = p_etab AND m.eleve_id = s.id
                       AND m.du <= (SELECT jour FROM j) AND (m.au IS NULL OR m.au > (SELECT jour FROM j))
                    HAVING count(*) > 0) m ON true
$$;

-- Cahier de textes (C3) : « élève majeur » pour la lecture famille, même règle unique.
CREATE OR REPLACE FUNCTION ent_cdt_eleve_majeur(p_etab UUID, p_eleve UUID)
RETURNS BOOLEAN LANGUAGE sql STABLE SET search_path = pg_catalog, public, pg_temp AS $$
    SELECT COALESCE((SELECT ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut, ent_aujourdhui_etab(p_etab))
                       FROM ent_eleve e WHERE e.etablissement_id = p_etab AND e.id = p_eleve), false)
$$;
