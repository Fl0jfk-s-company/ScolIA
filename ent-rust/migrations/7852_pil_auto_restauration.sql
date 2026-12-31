-- Socle 47, pour le 31 (AU10) et le 40 (R9) : activité des automatismes et restauration au pilotage. Des agrégats, jamais
-- une personne. Additive et rejouable.
INSERT INTO public.ref_pil_domaine (code, libelle, socle_source) VALUES ('automatismes', 'Automatisations', 31)
ON CONFLICT (code) DO NOTHING;

INSERT INTO public.ref_pil_indicateur (code, domaine_code, libelle, sensibilite, unite, lecteurs_action) VALUES
    ('automatismes.effets', 'automatismes', 'actions faites par les automatisations', 'S0', 'effectif', 'pilotage.lire + automatismes.lire'),
    ('automatismes.non_pertinentes', 'automatismes', 'actions des automatisations jugées non pertinentes par leur destinataire', 'S0', 'taux', 'pilotage.lire + automatismes.lire'),
    ('services.repas_passages', 'services', 'repas pris au self (passages enregistrés)', 'S0', 'effectif', 'pilotage.lire'),
    ('services.repas_gaspillage', 'services', 'restes et non servi par repas pesé (grammes)', 'S0', 'effectif', 'pilotage.lire')
ON CONFLICT (code) DO NOTHING;

INSERT INTO public.ref_pil_indicateur_version (id, indicateur_code, version, valide_du, definition, periode_min, k_defaut, complement)
SELECT md5('pil:' || v.code || ':1')::uuid, v.code, 1, DATE '2026-09-01', v.definition, 'mois', 5, false
FROM (VALUES
    ('automatismes.effets', 'actions faites par les automatisations sur la période'),
    ('automatismes.non_pertinentes', 'retours « non pertinente » rapportés aux actions faites sur la période'),
    ('services.repas_passages', 'repas pris au self (passages non annulés)'),
    ('services.repas_gaspillage', 'grammes de restes et de non servi par repas, sur les seuls services pesés')
) AS v(code, definition)
ON CONFLICT (indicateur_code, version) DO NOTHING;
