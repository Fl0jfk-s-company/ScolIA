-- Socle 9, lot X17 : l'annuaire Apple School Manager s'inscrit au registre des exports. Additive et rejouable.
-- NOT VALID, comme 7651 : les migrations sont rejouées à chaque démarrage et un lot suivant élargit la liste sans
-- que le rejeu de celle-ci échoue.
ALTER TABLE ent_ech_export DROP CONSTRAINT IF EXISTS ent_ech_export_type_export_check;
ALTER TABLE ent_ech_export ADD CONSTRAINT ent_ech_export_type_export_check
    CHECK (type_export IN ('lsl', 'lsun', 'notanet', 'parcoursup', 'onde', 'oneroster', 'sds', 'apple')) NOT VALID;
