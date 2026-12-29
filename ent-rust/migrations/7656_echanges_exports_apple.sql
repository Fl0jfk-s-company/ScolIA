-- Socle 9, lot X17 : l'annuaire Apple School Manager s'inscrit au registre des exports. Additive et rejouable.
-- 7651, déjà appliquée, ne change pas : son empreinte est vérifiée à chaque démarrage.
ALTER TABLE ent_ech_export DROP CONSTRAINT IF EXISTS ent_ech_export_type_export_check;
ALTER TABLE ent_ech_export ADD CONSTRAINT ent_ech_export_type_export_check
    CHECK (type_export IN ('lsl', 'lsun', 'notanet', 'parcoursup', 'onde', 'oneroster', 'sds', 'apple'));
