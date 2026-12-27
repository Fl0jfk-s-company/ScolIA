-- 3087 — Socle 49 (paie) : versement mobilité, FNAL et formation sortent des charges de sécurité sociale (645) pour les comptes
-- 6331 à 6333 du plan comptable général. Comptes ajoutés au plan des entités EXISTANTES (les suivantes les reçoivent par le plan
-- livré). Aucune table nouvelle ; rejouable (n'insère que les comptes absents). Les écritures déjà transmises ne changent pas.

INSERT INTO public.ent_cg_compte (id, etablissement_id, entite_id, numero, libelle, classe, nature, sensible, cree_le)
SELECT gen_random_uuid(), e.etablissement_id, e.id, c.numero, c.libelle, 6, 'general', false, now()
FROM public.ent_cg_entite e
CROSS JOIN (VALUES
    ('633100', 'Versement mobilité'),
    ('633200', 'Allocation logement (FNAL)'),
    ('633300', 'Participation à la formation professionnelle continue')
) AS c (numero, libelle)
WHERE NOT EXISTS (
    SELECT 1 FROM public.ent_cg_compte x
    WHERE x.etablissement_id = e.etablissement_id AND x.entite_id = e.id AND x.numero = c.numero
);
