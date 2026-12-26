-- 3080 — Socle 49 (paie) : compléments et corrections des valeurs 2026 de 3066 et 3071, au référentiel daté (`ent_paie_parametre`),
-- à l'état « saisi » : jamais appliqués sans validation par une AUTRE personne (R-RH53). Additive (aucune ligne existante modifiée)
-- et rejouable. SMIC en cours d'année (nouvelles versions datées), SMIC gelé de la réduction générale, paramètres de la réduction
-- générale, taux et seuils lus par le moteur et non encore semés, seuils de la taxe sur les salaires.
-- Les taux réduits maladie et allocations familiales de 3066 restent au référentiel mais ne sont plus lus à compter de 2026.
-- Taux en millionièmes (3 000 = 0,30 %), montants en centimes.

WITH v (code, cle, valeur, unite, du, au, source_texte, source_url) AS (
    VALUES
    ('smic_horaire', '', 1231, 'centimes', DATE '2026-06-01', DATE '2026-11-30', 'SMIC horaire brut au 1er juin 2026 : 12,31 euros (info.gouv.fr).', 'https://www.info.gouv.fr/actualite/le-smic-revalorise-le-1er-juin-2026'),
    ('smic_horaire', '', 1251, 'centimes', DATE '2026-12-01', NULL, 'Décret n° 2026-1082 du 25 novembre 2026 : SMIC horaire brut au 1er décembre 2026, 12,51 euros.', 'https://entreprendre.service-public.gouv.fr/actualites/A17008'),
    ('rgdu_smic_horaire', '', 1202, 'centimes', DATE '2026-01-01', DATE '2026-12-31', 'Réduction générale 2026 : SMIC du 1er janvier 2026 (12,02 euros) conservé toute l''année (service-public F24542).', 'https://entreprendre.service-public.gouv.fr/vosdroits/F24542'),
    ('rgdu_tmin', '', 20000, 'millioniemes', DATE '2026-01-01', NULL, 'Réduction générale dégressive unique 2026 : Tmin 0,0200 (service-public F24542).', 'https://entreprendre.service-public.gouv.fr/vosdroits/F24542'),
    ('rgdu_tdelta_moins_50', '', 378100, 'millioniemes', DATE '2026-01-01', NULL, 'Réduction générale 2026 : Tdelta 0,3781, moins de 50 salariés (service-public F24542).', 'https://entreprendre.service-public.gouv.fr/vosdroits/F24542'),
    ('rgdu_tdelta_50_et_plus', '', 382100, 'millioniemes', DATE '2026-01-01', NULL, 'Réduction générale 2026 : Tdelta 0,3821, 50 salariés et plus (service-public F24542).', 'https://entreprendre.service-public.gouv.fr/vosdroits/F24542'),
    ('rgdu_puissance', '', 1750000, 'millioniemes', DATE '2026-01-01', NULL, 'Réduction générale 2026 : puissance 1,75 (service-public F24542).', 'https://entreprendre.service-public.gouv.fr/vosdroits/F24542'),
    ('rgdu_seuil_smic', '', 3000000, 'millioniemes', DATE '2026-01-01', NULL, 'Réduction générale 2026 : sortie à 3 SMIC (service-public F24542).', 'https://entreprendre.service-public.gouv.fr/vosdroits/F24542'),
    ('rgdu_at_mp_max', '', 4900, 'millioniemes', DATE '2026-01-01', NULL, 'CSS art. D241-2-4 : réduction imputable sur la cotisation AT/MP dans la limite de 0,49 % de la rémunération.', 'https://entreprendre.service-public.gouv.fr/vosdroits/F24542'),
    ('taux_csa', '', 3000, 'millioniemes', DATE '2026-01-01', NULL, 'Contribution solidarité autonomie employeur 0,30 % (Bpifrance Création, taux 2026 de l''Urssaf).', 'https://bpifrance-creation.fr/boiteaoutils/cotisations-sociales-du-regime-general-salaries'),
    ('plafond_ss_horaire', '', 3000, 'centimes', DATE '2026-01-01', DATE '2026-12-31', 'Plafond horaire de la Sécurité sociale 2026 : 30 euros (service-public A18709).', 'https://entreprendre.service-public.gouv.fr/actualites/A18709'),
    ('stagiaire_taux_franchise', '', 150000, 'millioniemes', DATE '2026-01-01', NULL, 'Gratification de stage : franchise à 15 % du plafond horaire (service-public A18709).', 'https://entreprendre.service-public.gouv.fr/actualites/A18709'),
    ('apprenti_seuil_smic', '', 500000, 'millioniemes', DATE '2026-01-01', NULL, 'Apprentis, contrats depuis le 1er mars 2025 : exonération salariale jusqu''à 50 % du SMIC (79 % pour les contrats antérieurs).', 'https://entreprendre.service-public.gouv.fr/actualites/A18225'),
    ('hs_reduction_sal_taux', '', 113100, 'millioniemes', DATE '2026-01-01', NULL, 'Réduction salariale sur les heures supplémentaires et complémentaires : limite de 11,31 % (Urssaf).', 'https://www.urssaf.fr/accueil/employeur/beneficier-exonerations/exonerations-heures/reduction-cotisations-salariales.html'),
    ('hs_exoneration_ir_plafond', '', 750000, 'centimes', DATE '2026-01-01', NULL, 'Heures supplémentaires : exonération d''impôt dans la limite de 7 500 euros nets par an (service-public F2617).', 'https://www.service-public.gouv.fr/particuliers/vosdroits/F2617'),
    ('taxe_salaires_seuil_1', '', 922900, 'centimes', DATE '2026-01-01', DATE '2026-12-31', 'Taxe sur les salaires 2026, notice 2502 : premier seuil annuel par salarié, 9 229 euros.', 'https://www.impots.gouv.fr/sites/default/files/formulaires/2502-sd/2026/2502-sd_5582.pdf'),
    ('taxe_salaires_seuil_2', '', 1842300, 'centimes', DATE '2026-01-01', DATE '2026-12-31', 'Taxe sur les salaires 2026, notice 2502 : second seuil annuel par salarié, 18 423 euros.', 'https://www.impots.gouv.fr/sites/default/files/formulaires/2502-sd/2026/2502-sd_5582.pdf'),
    ('taxe_salaires_abattement', '', 2425600, 'centimes', DATE '2026-01-01', DATE '2026-12-31', 'CGI art. 1679 A, notice 2502 : abattement 2026 des associations et organismes assimilés, 24 256 euros.', 'https://www.impots.gouv.fr/sites/default/files/formulaires/2502-sd/2026/2502-sd_5582.pdf')
),
n AS (
    SELECT v.*,
           (SELECT COALESCE(max(p.version), 0) FROM public.ent_paie_parametre p
             WHERE p.code = v.code AND p.cle = v.cle AND p.idcc IS NULL)
           + row_number() OVER (PARTITION BY v.code, v.cle ORDER BY v.du) AS version
    FROM v
    WHERE NOT EXISTS (
        SELECT 1 FROM public.ent_paie_parametre p
        WHERE p.code = v.code AND p.cle = v.cle AND p.idcc IS NULL AND p.du = v.du
    )
)
INSERT INTO public.ent_paie_parametre
    (id, code, cle, idcc, version, valeur, unite, du, au, source_texte, source_url, etat, saisi_par, saisi_le)
SELECT gen_random_uuid(), n.code, n.cle, NULL, n.version, n.valeur, n.unite, n.du, n.au, n.source_texte, n.source_url, 'saisi',
       'ScolIA - corrections des valeurs 2026', TIMESTAMPTZ '2026-12-24 12:00:00+00'
FROM n;
