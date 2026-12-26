-- EQ060 : date du dernier rappel envoyé à la famille pour une place proposée.
ALTER TABLE ent_inscription_proposition_place ADD COLUMN IF NOT EXISTS rappel_le TIMESTAMPTZ;
