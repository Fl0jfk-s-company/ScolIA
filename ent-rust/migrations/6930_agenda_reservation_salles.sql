-- 2388 — Réservation de salles : parité avec l'application d'origine (module « réservation de salles »).
--
-- * Une seule réponse à « cette salle est-elle réservable ? » : `ent_salle.reservable` (écran des salles)
--   est désormais lu par l'agenda. Toutes les salles le sont par défaut (D-058) ; le drapeau, posé à faux
--   par défaut par le socle 5 sans jamais être consulté, est remis à vrai une fois.
-- * Matière et classe d'une réservation (facultatives), et fait « modifiee » (déplacement).

ALTER TABLE ent_salle ALTER COLUMN reservable SET DEFAULT true;
UPDATE ent_salle SET reservable = true
 WHERE reservable = false
   AND NOT EXISTS (SELECT 1 FROM ent_agenda_lieu_regle g
                    WHERE g.etablissement_id = ent_salle.etablissement_id
                      AND g.salle_id = ent_salle.id AND g.mode = 'jamais');
-- Les salles que la règle de l'agenda interdisait déjà le disent aussi au référentiel.
UPDATE ent_salle SET reservable = false
 WHERE EXISTS (SELECT 1 FROM ent_agenda_lieu_regle g
                WHERE g.etablissement_id = ent_salle.etablissement_id
                  AND g.salle_id = ent_salle.id AND g.mode = 'jamais');

ALTER TABLE ent_agenda_reservation
    ADD COLUMN IF NOT EXISTS matiere TEXT CHECK (matiere IS NULL OR length(matiere) <= 80),
    ADD COLUMN IF NOT EXISTS classe TEXT CHECK (classe IS NULL OR length(classe) <= 80);

ALTER TABLE ent_agenda_reservation_fait DROP CONSTRAINT IF EXISTS ent_agenda_reservation_fait_fait_check;
ALTER TABLE ent_agenda_reservation_fait ADD CONSTRAINT ent_agenda_reservation_fait_fait_check
    CHECK (fait IN ('demande', 'confirmee', 'refusee', 'annulee_demandeur', 'annulee_gestionnaire',
                    'tombee', 'modifiee'));
