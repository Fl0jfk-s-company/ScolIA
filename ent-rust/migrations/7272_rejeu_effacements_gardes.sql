-- 7272 — Socle 27, L26 (contre-revue). Additive et rejouable. Aucune donnée n'est touchée.

-- Au rejeu après restauration, la demande qui portait l'effacement peut manquer : la garde des photos et des coordonnées admet
-- aussi la ligne de rejeu, écrite dans la même transaction et pour CET élève et CE type.
ALTER TABLE public.cons_effacement_rejoue
    ADD COLUMN IF NOT EXISTS objet_type TEXT,
    ADD COLUMN IF NOT EXISTS objet_id UUID;

CREATE OR REPLACE FUNCTION public.ent_effacement_rgpd_en_cours(p_etab UUID, p_eleve UUID, p_type TEXT) RETURNS BOOLEAN
LANGUAGE sql STABLE
SET search_path = pg_catalog, public, pg_temp
AS $$
    SELECT EXISTS (SELECT 1 FROM public.cons_effacement e
                    WHERE e.id = NULLIF(current_setting('ent.effacement_rgpd', true), '')::uuid
                      AND e.etablissement_id = p_etab AND e.objet_type = p_type AND e.objet_id = p_eleve
                      AND e.valide_le IS NOT NULL AND e.etat IN ('a_executer', 'echec', 'execute'))
        OR EXISTS (SELECT 1 FROM public.cons_effacement_rejoue r
                    WHERE r.effacement_id = NULLIF(current_setting('ent.effacement_rgpd', true), '')::uuid
                      AND r.etablissement_id = p_etab AND r.objet_type = p_type AND r.objet_id = p_eleve
                      AND r.rejoue_le = now())
$$;

-- Corps de 7271, avec en plus la scolarité d'une année à venir (réinscription saisie avant que l'année n'existe).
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
        OR EXISTS (SELECT 1 FROM ent_eleve_scolarite_annee s
                    WHERE s.etablissement_id = p_etab AND s.eleve_id = p_eleve
                      AND CASE WHEN s.annee_scolaire ~ '^[0-9]{4}-[0-9]{4}$'
                               THEN make_date(left(s.annee_scolaire, 4)::int, 9, 1) > p_jour ELSE false END)
$$;
