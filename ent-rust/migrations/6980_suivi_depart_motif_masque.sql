-- Le motif d'un départ écrit par une famille apparaissait dans le suivi lu par l'autre parent. Les lignes déjà écrites
-- sont reconnues à leur texte, identique au motif annoncé gardé sur la fiche de départ du même dossier ; elles restent
-- visibles de l'établissement.
UPDATE ent_inscription_suivi_dossier s
   SET visible_famille = false
 WHERE s.visible_famille
   AND s.kind = 'statut' AND s.statut_apres = 'non_reinscription_famille'
   AND EXISTS (SELECT 1 FROM ent_depart d
                WHERE d.etablissement_id = s.etablissement_id AND d.dossier_id = s.dossier_id
                  AND d.motif_annonce = s.texte);
