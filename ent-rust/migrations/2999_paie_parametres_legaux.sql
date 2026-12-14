-- 2999 — Socle 49 (paie) : valeurs légales publiques du temps de travail, versées au référentiel daté de RH11 (`ent_paie_parametre`).
--
-- Pas de nouvelle table : le référentiel daté, sourcé et à double validation existe (2980). Cette migration y dépose les valeurs légales
-- publiques en vigueur (majorations des heures supplémentaires et complémentaires, durée légale, contingent) avec leur source.
-- Chaque valeur est déposée à l'état « saisi » par « ScolIA - reprise des valeurs légales » : elle ne s'applique à aucun calcul tant
-- qu'une AUTRE personne ne l'a pas validée (R-RH53). Aucune valeur n'est donc appliquée sans relecture humaine.
-- Les lignes de la convention collective EPNL (idcc 3218) sont des valeurs supplétives LÉGALES posées en attente : leur source commence
-- par « À CONFIRMER » ; elles sont à remplacer par l'accord de branche (majoration de nuit, de dimanche, de jour férié : aucune valeur
-- légale, donc aucune ligne, à saisir d'après la convention). Rejouable : une ligne déjà présente n'est pas redéposée.
-- Taux en millionièmes (250 000 = 25 %), durées en centièmes d'heure.

WITH v (code, cle, idcc, valeur, unite, du, source_texte, source_url) AS (
    VALUES
    ('majoration_hs', 'tranche_1', NULL, 250000, 'millioniemes', DATE '2017-01-01',
     'Code du travail, art. L3121-36 : majoration de 25 % pour chacune des 8 premières heures supplémentaires (36e à 43e heure de la semaine), à défaut d''accord.',
     'https://code.travail.gouv.fr/contribution/heures-supplementaires'),
    ('majoration_hs', 'tranche_2', NULL, 500000, 'millioniemes', DATE '2017-01-01',
     'Code du travail, art. L3121-36 : majoration de 50 % pour les heures suivantes (à partir de la 44e heure de la semaine), à défaut d''accord.',
     'https://code.travail.gouv.fr/contribution/heures-supplementaires'),
    ('majoration_hs_plancher_accord', '', NULL, 100000, 'millioniemes', DATE '2017-01-01',
     'Code du travail, art. L3121-33 : un accord d''entreprise ou de branche peut fixer un autre taux, jamais inférieur à 10 %.',
     'https://code.travail.gouv.fr/contribution/heures-supplementaires'),
    ('majoration_hc', 'tranche_1', NULL, 100000, 'millioniemes', DATE '2017-01-01',
     'Code du travail, art. L3123-28 et L3123-29 : majoration de 10 % pour les heures complémentaires dans la limite du dixième de la durée contractuelle.',
     NULL),
    ('majoration_hc', 'tranche_2', NULL, 250000, 'millioniemes', DATE '2017-01-01',
     'Code du travail, art. L3123-28 et L3123-29 : majoration de 25 % au-delà du dixième de la durée contractuelle, quand un accord porte la limite au-delà.',
     NULL),
    ('plafond_hc_legal', '', NULL, 100000, 'millioniemes', DATE '2017-01-01',
     'Code du travail, art. L3123-28 : heures complémentaires limitées au dixième de la durée contractuelle, sauf accord de branche étendu.',
     NULL),
    ('plafond_hc_accord', '', NULL, 333333, 'millioniemes', DATE '2017-01-01',
     'Code du travail, art. L3123-20 : un accord de branche étendu peut porter la limite au tiers (arrondi au millionième). À CONFIRMER : dépend de l''accord de branche.',
     NULL),
    ('duree_legale_hebdo', '', NULL, 3500, 'nombre', DATE '2017-01-01',
     'Code du travail, art. L3121-27 : durée légale de 35 heures par semaine (3 500 centièmes d''heure).',
     'https://code.travail.gouv.fr/contribution/heures-supplementaires'),
    ('heures_temps_plein_mensuelles', '', NULL, 15167, 'nombre', DATE '2017-01-01',
     'Code du travail, art. L3121-27 : 35 heures par semaine, soit 151,67 heures par mois (35 x 52 / 12, soit 15 167 centièmes d''heure).',
     NULL),
    ('contingent_heures_sup', '', NULL, 22000, 'nombre', DATE '2017-01-01',
     'Code du travail, art. D3121-24 : contingent annuel de 220 heures supplémentaires à défaut d''accord (22 000 centièmes d''heure). À CONFIRMER si un accord s''applique.',
     NULL),
    ('ccn_majoration_hs', 'tranche_1', '3218', 250000, 'millioniemes', DATE '2017-01-01',
     'À CONFIRMER (convention EPNL, idcc 3218) : valeur légale supplétive, art. L3121-36, à remplacer par l''accord de branche s''il en fixe une autre.',
     NULL),
    ('ccn_majoration_hs', 'tranche_2', '3218', 500000, 'millioniemes', DATE '2017-01-01',
     'À CONFIRMER (convention EPNL, idcc 3218) : valeur légale supplétive, art. L3121-36, à remplacer par l''accord de branche s''il en fixe une autre.',
     NULL),
    ('ccn_contingent_heures_sup', '', '3218', 22000, 'nombre', DATE '2017-01-01',
     'À CONFIRMER (convention EPNL, idcc 3218) : valeur légale supplétive, art. D3121-24 (220 heures), à remplacer par l''accord de branche.',
     NULL)
)
INSERT INTO public.ent_paie_parametre
    (id, code, cle, idcc, version, valeur, unite, du, au, source_texte, source_url, etat, saisi_par, saisi_le)
SELECT gen_random_uuid(), v.code, v.cle, v.idcc, 1, v.valeur, v.unite, v.du, NULL, v.source_texte, v.source_url, 'saisi',
       'ScolIA - reprise des valeurs légales', TIMESTAMPTZ '2026-12-13 20:00:00+00'
FROM v
WHERE NOT EXISTS (
    SELECT 1 FROM public.ent_paie_parametre p
    WHERE p.code = v.code AND p.cle = v.cle AND COALESCE(p.idcc, '') = COALESCE(v.idcc, '')
);
