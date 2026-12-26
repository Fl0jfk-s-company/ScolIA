-- 6981 — Effacement du contenu des brouillons d'action jamais confirmés (socle 30 : « 15 min, puis l'état seulement »).
--
-- La garde de 2602 interdit de modifier l'aperçu d'un brouillon : elle l'autorise désormais dans un seul cas, le remettre à
-- vide sur un brouillon abandonné, expiré ou refusé à la re-vérification. Tout le reste est inchangé.
CREATE OR REPLACE FUNCTION public.ent_brouillon_action_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.origine IS DISTINCT FROM OLD.origine OR NEW.commande_code IS DISTINCT FROM OLD.commande_code
       OR NEW.auteur_user_id IS DISTINCT FROM OLD.auteur_user_id
       OR NEW.destinataire_user_id IS DISTINCT FROM OLD.destinataire_user_id
       OR NEW.destinataire_mission_type_id IS DISTINCT FROM OLD.destinataire_mission_type_id
       OR NEW.niveau IS DISTINCT FROM OLD.niveau OR NEW.empreinte IS DISTINCT FROM OLD.empreinte
       OR (NEW.apercu_texte_scelle IS DISTINCT FROM OLD.apercu_texte_scelle
           AND NOT (NEW.apercu_texte_scelle = '' AND NEW.etat IN ('abandonne', 'expire', 'refuse_reverification')))
       OR NEW.expire_le IS DISTINCT FROM OLD.expire_le OR NEW.created_at IS DISTINCT FROM OLD.created_at THEN
        RAISE EXCEPTION 'ent_brouillon_action : un brouillon ne se modifie pas, il change seulement d''état' USING ERRCODE = '42501';
    END IF;
    IF NEW.etat IS DISTINCT FROM OLD.etat AND NOT (
           (OLD.etat = 'propose' AND NEW.etat IN ('confirme', 'abandonne', 'expire', 'refuse_reverification', 'echec'))
        OR (OLD.etat = 'confirme' AND NEW.etat IN ('execute', 'echec'))) THEN
        RAISE EXCEPTION 'ent_brouillon_action : transition % -> % interdite', OLD.etat, NEW.etat USING ERRCODE = '42501';
    END IF;
    RETURN NEW;
END;
$$;
