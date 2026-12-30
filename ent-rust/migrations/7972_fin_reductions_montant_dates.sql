-- Socle 24, lot F8 : réduction en montant annuel, et attribution datée (FAC-133, FAC-134). Additive et rejouable.
ALTER TABLE ent_fin_reduction ADD COLUMN IF NOT EXISTS montant_centimes BIGINT;
ALTER TABLE ent_fin_reduction DROP CONSTRAINT IF EXISTS ent_fin_reduction_taux_chk;
ALTER TABLE ent_fin_reduction ADD CONSTRAINT ent_fin_reduction_taux_chk CHECK (
    (montant_centimes IS NULL AND taux_bps BETWEEN 1 AND 10000)
    OR (montant_centimes BETWEEN 1 AND 10000000 AND taux_bps = 0 AND nature <> 'fratrie'));
ALTER TABLE ent_fin_reduction_eleve ADD COLUMN IF NOT EXISTS du DATE;
ALTER TABLE ent_fin_reduction_eleve ADD COLUMN IF NOT EXISTS au DATE;

-- F7 (R-F8, S-155) : relevé informatif pour le parent titulaire qui ne paie pas. Non par défaut.
ALTER TABLE ent_fin_seuil_emission ADD COLUMN IF NOT EXISTS releve_non_payeur BOOLEAN NOT NULL DEFAULT false;
