-- 7323 — Socle 39 : la PFMP (lycée professionnel) rejoint les dispositifs fournis (`39_STAGES.md` §9.1). Elle avait été
-- écartée du premier lot (D-052) ; le décompte des semaines pour l'examen et l'évaluation de la période en entreprise
-- en ont besoin. Inactive tant que la direction ne l'active pas. Additive et rejouable.

INSERT INTO ref_stage_dispositif (code, libelle, ordre, observation_seule, regime_at, allocation, texte_source) VALUES
    ('pfmp', 'Période de formation en milieu professionnel (CAP, bac pro)', 25, false, true, true,
     'C. éduc. L124-1 à L124-20, D337-4 et D337-65, convention-type DGESCO de septembre 2023')
ON CONFLICT (code) DO NOTHING;
