-- Socle 38, EX16 (EXA-431) : réussite aux examens au catalogue du pilotage, agrégée et masquée sous 5 (R-EX28).
INSERT INTO public.ref_pil_indicateur (code, domaine_code, libelle, sensibilite, unite, lecteurs_action) VALUES
    ('resultats.reussite_examens', 'resultats', 'réussite aux examens', 'S0', 'taux', 'pilotage.lire')
ON CONFLICT (code) DO NOTHING;
INSERT INTO public.ref_pil_indicateur_version (id, indicateur_code, version, valide_du, definition, periode_min, k_defaut, complement)
SELECT md5('pil:resultats.reussite_examens:1')::uuid, 'resultats.reussite_examens', 1, DATE '2026-09-01',
       'candidats admis / candidats présents (résultats officiels finals et publiés de la période), par examen', 'annee', 5, true
ON CONFLICT (id) DO NOTHING;
INSERT INTO public.ref_pil_indicateur_axe (indicateur_version_id, axe_code, ordre)
VALUES (md5('pil:resultats.reussite_examens:1')::uuid, 'nat', 1)
ON CONFLICT DO NOTHING;
