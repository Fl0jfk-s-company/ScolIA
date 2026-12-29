-- 8100 — Contrôle comptabilité du 24/12 : un personnel n'agit pas sur son propre compte de famille.
-- Une seule définition : le foyer est « le sien » si l'un de ses comptes ou l'une de ses fiches (individu, 279) y est
-- responsable d'un élève, payeur, membre, signataire d'un mandat ou élève. Elle ne fait que restreindre.
CREATE OR REPLACE FUNCTION public.ent_fin_foyer_de_l_acteur(etab UUID, usr UUID, foyer UUID) RETURNS BOOLEAN
LANGUAGE sql STABLE
SET search_path = pg_catalog, public, pg_temp
AS $$
    WITH moi AS (
        SELECT public.ent_individu_personnes_du_compte(etab, usr) AS ps,
               public.ent_individu_comptes(etab, usr) AS us
    )
    SELECT usr IS NOT NULL AND foyer IS NOT NULL AND (
           EXISTS (SELECT 1 FROM public.ent_eleve_lien l CROSS JOIN moi
                     LEFT JOIN public.ent_eleve_lien_finance f ON f.etablissement_id = l.etablissement_id AND f.lien_id = l.id
                    WHERE l.etablissement_id = etab AND (l.foyer_id = foyer OR f.foyer_payeur_id = foyer)
                      AND (l.personne_id = ANY(moi.ps) OR l.user_id = ANY(moi.us)))
        OR EXISTS (SELECT 1 FROM public.ent_foyer_membre m, moi
                    WHERE m.etablissement_id = etab AND m.foyer_id = foyer AND m.personne_id = ANY(moi.ps)
                      AND (m.au IS NULL OR m.au >= current_date))
        OR EXISTS (SELECT 1 FROM public.ent_fac_sepa_mandat s, moi
                    WHERE s.etablissement_id = etab AND s.foyer_id = foyer AND s.payeur_user_id = ANY(moi.us))
        OR EXISTS (SELECT 1 FROM public.ent_fin_compte c, moi
                    WHERE c.etablissement_id = etab AND c.foyer_id = foyer AND c.personne_id = ANY(moi.ps))
        OR EXISTS (SELECT 1 FROM public.ent_eleve_compte ec
                     JOIN public.ent_eleve_lien l ON l.etablissement_id = ec.etablissement_id AND l.eleve_id = ec.eleve_id
                    CROSS JOIN moi
                    WHERE ec.etablissement_id = etab AND l.foyer_id = foyer AND ec.user_id = ANY(moi.us)))
$$;
