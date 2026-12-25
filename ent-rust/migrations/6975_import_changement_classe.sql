-- Réimport de rentrée (socle 9) : pour une ligne d'élève déjà présent, le changement de classe
-- vu à l'aperçu et la décision prise (appliquer ou garder), conservés sur la ligne du lot.
ALTER TABLE ent_import_ligne ADD COLUMN IF NOT EXISTS classe_avant_id UUID;
ALTER TABLE ent_import_ligne ADD COLUMN IF NOT EXISTS classe_cible_id UUID;
ALTER TABLE ent_import_ligne ADD COLUMN IF NOT EXISTS classe_origine TEXT;
ALTER TABLE ent_import_ligne ADD COLUMN IF NOT EXISTS classe_decision TEXT;

ALTER TABLE ent_import_ligne DROP CONSTRAINT IF EXISTS ent_import_ligne_classe_chk;
ALTER TABLE ent_import_ligne ADD CONSTRAINT ent_import_ligne_classe_chk CHECK (
    classe_decision IS NULL OR classe_decision IN ('appliquer', 'garder', 'changee', 'impossible'));
