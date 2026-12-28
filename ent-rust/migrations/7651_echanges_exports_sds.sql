-- Socle 9, lot X17 : l'annuaire au format Microsoft SDS s'inscrit au même registre. Additive et rejouable.
-- NOT VALID : les migrations sont rejouées à chaque démarrage et une migration suivante élargit la liste (7656) ;
-- sans cela, le rejeu échouerait dès qu'un export d'un type ajouté plus tard est au registre.
ALTER TABLE ent_ech_export DROP CONSTRAINT IF EXISTS ent_ech_export_type_export_check;
ALTER TABLE ent_ech_export ADD CONSTRAINT ent_ech_export_type_export_check
    CHECK (type_export IN ('lsl', 'lsun', 'notanet', 'parcoursup', 'onde', 'oneroster', 'sds')) NOT VALID;
