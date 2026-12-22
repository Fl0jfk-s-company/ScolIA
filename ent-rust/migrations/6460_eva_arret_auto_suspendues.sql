-- Socle 21, réglage proposé (22 décembre 2026, PE01) : l'arrêt AUTOMATIQUE des notes ne publie plus les évaluations
-- retirées pour vérification ou « en cours de correction », sauf si l'établissement le demande. L'arrêt fait par la
-- direction les publie comme avant. Additif et rejouable ; aucun arrêt déjà pris n'est modifié (défaut false).

ALTER TABLE eva_reglage ADD COLUMN IF NOT EXISTS arret_auto_publie_suspendues BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE eva_reglage_historique ADD COLUMN IF NOT EXISTS arret_auto_publie_suspendues BOOLEAN NOT NULL DEFAULT false;
-- Décision prise À L'ARRÊT de la classe (un changement ultérieur du réglage ne la modifie pas) : tant qu'elles ne sont pas
-- publiées, les évaluations retirées ou en correction ne comptent ni dans les moyennes ni dans l'instantané.
ALTER TABLE eva_periode_etat ADD COLUMN IF NOT EXISTS exclut_suspendues BOOLEAN NOT NULL DEFAULT false;

-- L'historique des règles (461) reprend la nouvelle colonne.
CREATE OR REPLACE FUNCTION ent_trg_eva_reglage_historique() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO eva_reglage_historique (
        id, etablissement_id, reglage_id, version, echelle, pas_saisie, arrondi_precision, arrondi_mode,
        arrondi_note_ramenee_precision, arrondi_note_ramenee_mode, arrondi_sous_matiere_precision,
        arrondi_sous_matiere_mode, arrondi_matiere_precision, arrondi_matiere_mode,
        arrondi_periode_precision, arrondi_periode_mode, ponderation, non_rendu, bonus, bonus_seuil,
        sous_matieres, generale, methode_annuelle, plafonner_echelle, mediane_paire, seuil_effectif_stats,
        stats_familles, mediane_familles, figee, modifie_par, arret_auto_publie_suspendues)
    VALUES (
        gen_random_uuid(), NEW.etablissement_id, NEW.id, NEW.version, NEW.echelle, NEW.pas_saisie,
        NEW.arrondi_precision, NEW.arrondi_mode, NEW.arrondi_note_ramenee_precision, NEW.arrondi_note_ramenee_mode,
        NEW.arrondi_sous_matiere_precision, NEW.arrondi_sous_matiere_mode, NEW.arrondi_matiere_precision,
        NEW.arrondi_matiere_mode, NEW.arrondi_periode_precision, NEW.arrondi_periode_mode,
        NEW.ponderation, NEW.non_rendu, NEW.bonus, NEW.bonus_seuil, NEW.sous_matieres, NEW.generale,
        NEW.methode_annuelle, NEW.plafonner_echelle, NEW.mediane_paire, NEW.seuil_effectif_stats,
        NEW.stats_familles, NEW.mediane_familles, NEW.fige_le IS NOT NULL, NEW.modifie_par,
        NEW.arret_auto_publie_suspendues);
    RETURN NULL;
END
$$;
