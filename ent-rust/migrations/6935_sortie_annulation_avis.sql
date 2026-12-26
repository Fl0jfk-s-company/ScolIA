-- 6935 — Annulation d'une sortie : avis « annulation » à la cuisine et aux transporteurs.
-- Les contraintes gardent leur nom (les migrations 645 et 649, rejouables, ne les reposent pas).
DO $$
BEGIN
    ALTER TABLE ent_sortie_repas_avis DROP CONSTRAINT IF EXISTS ent_sortie_repas_avis_type_check;
    ALTER TABLE ent_sortie_repas_avis ADD CONSTRAINT ent_sortie_repas_avis_type_check
        CHECK (type IN ('commande', 'avenant', 'annulation'));
    ALTER TABLE ent_sortie_repas_avis DROP CONSTRAINT IF EXISTS ent_sortie_repas_avis_statut_check;
    ALTER TABLE ent_sortie_repas_avis ADD CONSTRAINT ent_sortie_repas_avis_statut_check
        CHECK (statut IN ('a_envoyer', 'envoye', 'echec', 'sans_destinataire', 'annule'));
    ALTER TABLE ent_sortie_envoi DROP CONSTRAINT IF EXISTS ent_sortie_envoi_type_v1_chk;
    ALTER TABLE ent_sortie_envoi ADD CONSTRAINT ent_sortie_envoi_type_v1_chk CHECK (
        -- 'message' : message libre à un transporteur, sans pièce jointe.
        type IN ('demande_devis', 'relance', 'bon_commande', 'avenant', 'liste_nominative', 'annulation', 'message'));
END
$$;
