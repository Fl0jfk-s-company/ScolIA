-- 7271 — Socle 27, L26 : dernières gardes avant d'effacer. Additive et rejouable. Aucune donnée n'est touchée.

-- Un élève présent ou attendu ne s'efface pas, même si sa sortie avait fait partir la durée. Un seul indice suffit : dans le doute,
-- on garde. Lu au recensement, à la préparation d'un lot et dans la transaction même de l'effacement.
CREATE OR REPLACE FUNCTION public.cons_eleve_present(p_etab UUID, p_eleve UUID, p_jour DATE) RETURNS BOOLEAN
LANGUAGE sql STABLE SET search_path = pg_catalog, public, pg_temp AS $$
    SELECT EXISTS (SELECT 1 FROM ent_eleve e
                    WHERE e.etablissement_id = p_etab AND e.id = p_eleve AND e.statut IN ('a_venir', 'scolarise'))
        OR EXISTS (SELECT 1 FROM ent_eleve_scolarisation s
                    WHERE s.etablissement_id = p_etab AND s.eleve_id = p_eleve
                      AND (s.date_sortie IS NULL OR s.date_sortie >= p_jour))
        OR EXISTS (SELECT 1 FROM ent_eleve_inscription i
                     JOIN ent_annee_scolaire a ON a.etablissement_id = i.etablissement_id AND a.id = i.annee_id
                    WHERE i.etablissement_id = p_etab AND i.eleve_id = p_eleve
                      AND i.etat IN ('prevue', 'confirmee', 'en_cours') AND a.date_fin >= p_jour)
        -- Dossier d'inscription de moins de deux ans : rattaché à l'élève, ou à son nom et à sa naissance, ou à son INE.
        OR EXISTS (SELECT 1 FROM ent_eleve e
                     JOIN ent_inscription_dossier d ON d.etablissement_id = e.etablissement_id
                      AND (d.eleve_id = e.id
                           OR (d.eleve_id IS NULL
                               AND (d.eleve_ine = e.ine
                                    OR (lower(d.eleve_nom) = lower(e.nom) AND lower(d.eleve_prenom) = lower(e.prenom)
                                        AND d.eleve_date_naissance = e.date_naissance))))
                    WHERE e.etablissement_id = p_etab AND e.id = p_eleve
                      AND d.statut NOT IN ('refuse', 'desistement') AND d.updated_at >= p_jour - INTERVAL '2 years')
$$;

-- Deux personnes valident toute suppression en fin de conservation. Réglable (0) pour l'école où une seule personne s'en charge ; les
-- dossiers d'élèves en demandent toujours deux. Rangé avec les réglages d'accès, journalisés dans `rgp_reglage_journal`.
ALTER TABLE public.rgp_reglage
    ADD COLUMN IF NOT EXISTS suppression_deux_personnes INTEGER NOT NULL DEFAULT 1;
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conrelid = 'public.rgp_reglage'::regclass AND conname = 'rgp_reglage_suppression_deux_personnes_chk') THEN
        ALTER TABLE public.rgp_reglage ADD CONSTRAINT rgp_reglage_suppression_deux_personnes_chk CHECK (suppression_deux_personnes IN (0, 1));
    END IF;
END
$$;
