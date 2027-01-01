-- 8136 — AS10 : un envoi refusé entre dans la file de la vie scolaire (elle l'écarte, ou l'applique s'il est seulement
-- trop ancien). Seule la contrainte de décision change : un refus peut désormais être « tranché ».
ALTER TABLE public.ent_appel_operation DROP CONSTRAINT IF EXISTS ent_appel_operation_tranche_ck;
ALTER TABLE public.ent_appel_operation ADD CONSTRAINT ent_appel_operation_tranche_ck CHECK (
    (tranche_decision IS NULL) = (tranche_le IS NULL AND tranche_par IS NULL)
    AND (tranche_decision IS NULL OR resultat IN ('conflit', 'refusee')));
