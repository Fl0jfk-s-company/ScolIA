-- Import d'élèves : deux responsables légaux sont placés dans le même foyer faute d'indication
-- dans le fichier ; la personne qui importe peut les déclarer séparés avant validation.
ALTER TABLE ent_import_ligne ADD COLUMN IF NOT EXISTS resp_separes BOOLEAN NOT NULL DEFAULT false;
