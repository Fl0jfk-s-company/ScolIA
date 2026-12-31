-- Socle 46, DEM13 (IVD-256) : taux de participation aux élections, agrégé, au catalogue du pilotage.
INSERT INTO public.ref_pil_domaine (code, libelle, socle_source) VALUES ('democratie', 'Vie démocratique', 46)
ON CONFLICT (code) DO NOTHING;
INSERT INTO public.ref_pil_indicateur (code, domaine_code, libelle, sensibilite, unite, lecteurs_action) VALUES
    ('democratie.participation', 'democratie', 'participation aux élections des instances', 'S0', 'taux', 'pilotage.lire')
ON CONFLICT (code) DO NOTHING;
INSERT INTO public.ref_pil_indicateur_version (id, indicateur_code, version, valide_du, definition, periode_min, k_defaut, complement)
SELECT md5('pil:democratie.participation:1')::uuid, 'democratie.participation', 1, DATE '2026-09-01',
       'électeurs ayant émargé / électeurs inscrits, pour les scrutins de la période, par catégorie d''électeurs', 'annee', 5, false
ON CONFLICT (id) DO NOTHING;
