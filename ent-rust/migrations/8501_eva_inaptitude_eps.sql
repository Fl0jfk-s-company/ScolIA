-- Socle 34 → 21 (lot S4) : une inaptitude EPS enregistrée par l'infirmerie (`ent_san_inaptitude`) n'atteignait pas les
-- notes, qui ne lisaient que la table de simulation du port (`eva_dispense_port`). La fonction reste le seul point de
-- lecture ; elle ne rend que la nature, jamais de motif ni d'incapacités (R-S4).
CREATE OR REPLACE FUNCTION eva_dispense_a_la_date(p_etab uuid, p_eleve uuid, p_matiere uuid, p_jour date)
RETURNS text LANGUAGE sql STABLE SET search_path = pg_catalog, public, pg_temp AS $$
    SELECT x.nature
      FROM (
        SELECT d.nature, d.id
          FROM eva_dispense_port d
         WHERE d.etablissement_id = p_etab AND d.eleve_id = p_eleve AND d.retiree_le IS NULL
           AND d.du <= p_jour AND (d.au IS NULL OR d.au >= p_jour)
           AND (d.matiere_id IS NULL OR d.matiere_id = p_matiere)
        UNION ALL
        SELECT CASE i.nature WHEN 'totale' THEN 'inaptitude_totale' ELSE 'inaptitude_partielle' END, i.id
          FROM ent_san_inaptitude i
          JOIN ent_matiere m ON m.etablissement_id = i.etablissement_id AND m.id = p_matiere
         WHERE i.etablissement_id = p_etab AND i.eleve_id = p_eleve AND i.matiere = 'eps'
           AND i.du <= p_jour AND i.au >= p_jour AND (i.levee_le IS NULL OR i.levee_le > p_jour)
           AND (upper(COALESCE(m.code, '')) = 'EPS' OR lower(btrim(m.libelle)) LIKE 'eps%'
                OR lower(btrim(m.libelle)) LIKE 'éducation physique%')
      ) x
     ORDER BY CASE x.nature WHEN 'dispense' THEN 0 WHEN 'inaptitude_totale' THEN 1 ELSE 2 END, x.id
     LIMIT 1
$$;
