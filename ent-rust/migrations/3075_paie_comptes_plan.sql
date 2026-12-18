-- 3075 — Socle 49 (paie), RH19c : comptes de paie manquants au plan des entités comptables EXISTANTES (les entités créées ensuite les
-- reçoivent par le plan livré, `PLAN_ANC`). Comptes À CONFIRMER par l'expert-comptable (libellés marqués) : 442100 (prélèvement à la
-- source), 428200 / 438200 (dettes de congés payés), 641200 / 645100 (charges sur congés payés). Aucune table nouvelle ; rejouable
-- (n'insère que les comptes absents). `nature` et `sensible` suivent les règles du plan (aucun de ces comptes n'est collectif ni sensible).

INSERT INTO public.ent_cg_compte (id, etablissement_id, entite_id, numero, libelle, classe, nature, sensible, cree_le)
SELECT gen_random_uuid(), e.etablissement_id, e.id, c.numero, c.libelle, substr(c.numero, 1, 1)::smallint, 'general', false, now()
FROM public.ent_cg_entite e
CROSS JOIN (VALUES
    ('442100', 'État, prélèvement à la source (À CONFIRMER)'),
    ('428200', 'Personnel, dettes de congés payés (À CONFIRMER)'),
    ('438200', 'Organismes sociaux, charges sur congés payés (À CONFIRMER)'),
    ('641200', 'Congés payés, charges de personnel (À CONFIRMER)'),
    ('645100', 'Charges sociales sur congés payés (À CONFIRMER)')
) AS c (numero, libelle)
WHERE NOT EXISTS (
    SELECT 1 FROM public.ent_cg_compte x
    WHERE x.etablissement_id = e.etablissement_id AND x.entite_id = e.id AND x.numero = c.numero
);
