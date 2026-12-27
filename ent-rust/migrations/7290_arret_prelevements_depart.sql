-- 7290 — Départ d'un élève : arrêt des prélèvements encore « prévus » (F16).
-- Par défaut l'ENT PROPOSE l'arrêt et le gestionnaire confirme ; la case ci-dessous l'automatise à l'enregistrement de la
-- sortie. Un prélèvement déjà remis à la banque n'est jamais modifié. Additive et rejouable.

ALTER TABLE ent_fin_parametres
    ADD COLUMN IF NOT EXISTS arret_prelevements_depart_auto BOOLEAN NOT NULL DEFAULT false;
