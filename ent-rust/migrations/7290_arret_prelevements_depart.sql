-- 7290 — Départ d'un élève : arrêt des prélèvements encore « prévus » (F16).
-- Par défaut l'ENT PROPOSE l'arrêt et le gestionnaire confirme ; la case ci-dessous l'automatise à l'enregistrement de la
-- sortie. Un prélèvement déjà remis à la banque n'est jamais modifié. Additive et rejouable.

ALTER TABLE ent_fin_parametres
    ADD COLUMN IF NOT EXISTS arret_prelevements_depart_auto BOOLEAN NOT NULL DEFAULT false;

-- L'arrêt porte sur la facture, pas seulement sur les prélèvements déjà préparés : sans cette trace, le lot suivant
-- reprendrait les échéances postérieures au départ. Il cesse seul quand l'avoir de sortie est émis (le reste est alors
-- vraiment dû), ou quand la comptabilité le lève.
CREATE TABLE IF NOT EXISTS public.ent_fin_arret_prelevement (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    facture_id UUID NOT NULL REFERENCES public.ent_fac_facture (id) ON DELETE CASCADE,
    a_compter_du DATE NOT NULL,
    pose_par UUID,
    pose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, facture_id)
);
SELECT public.ent_rls_poser(ARRAY['ent_fin_arret_prelevement']);

-- Règle unique : cette échéance n'est pas prélevée tant que l'arrêt tient.
CREATE OR REPLACE FUNCTION public.ent_fin_echeance_arretee(p_etab UUID, p_facture UUID, p_echeance DATE) RETURNS boolean
LANGUAGE sql STABLE
SET search_path = pg_catalog, public, pg_temp
AS $$
    SELECT EXISTS (
        SELECT 1 FROM public.ent_fin_arret_prelevement a
         WHERE a.etablissement_id = p_etab AND a.facture_id = p_facture AND a.a_compter_du <= p_echeance
           AND NOT EXISTS (
               SELECT 1 FROM public.ent_fac_ligne o
                 JOIN public.ent_fac_ligne l ON l.etablissement_id = o.etablissement_id AND l.ligne_origine_id = o.id
                 JOIN public.ent_fac_facture v ON v.etablissement_id = l.etablissement_id AND v.id = l.facture_id
                WHERE o.etablissement_id = p_etab AND o.facture_id = p_facture
                  AND v.type_piece = 'avoir' AND v.statut = 'emise' AND l.source_cle LIKE 'sortie:%'
                  AND v.emise_at >= a.pose_le));
$$;
