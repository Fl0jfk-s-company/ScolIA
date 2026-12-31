-- Socle 4, A9 (ADM-04) : décès d'une personne (responsable, contact). Gardé avec le « ne pas
-- solliciter » : plus aucun message ne part vers elle. Migration additive et rejouable.

ALTER TABLE ent_personne_reserve ADD COLUMN IF NOT EXISTS decede_le DATE;
ALTER TABLE ent_personne_reserve ADD COLUMN IF NOT EXISTS decede_declare_le TIMESTAMPTZ;
ALTER TABLE ent_personne_reserve ADD COLUMN IF NOT EXISTS decede_declare_par UUID;
