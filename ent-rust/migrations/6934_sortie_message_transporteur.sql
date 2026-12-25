-- 6934 — Sorties : message libre à un transporteur (file d'envoi existante, sans pièce jointe).
DO $$
BEGIN
    ALTER TABLE ent_sortie_envoi DROP CONSTRAINT IF EXISTS ent_sortie_envoi_type_v1_chk;
    ALTER TABLE ent_sortie_envoi ADD CONSTRAINT ent_sortie_envoi_type_v1_chk CHECK (
        type IN ('demande_devis', 'relance', 'bon_commande', 'avenant', 'liste_nominative', 'annulation',
                 'message'));
END
$$;
