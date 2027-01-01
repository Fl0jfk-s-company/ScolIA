-- Socle 41, lot I2 (INT-263) : compte rendu d'un cas de nuit transmis à la direction, une fois.
ALTER TABLE ent_internat_cas ADD COLUMN IF NOT EXISTS compte_rendu_le TIMESTAMPTZ;
ALTER TABLE ent_internat_cas ADD COLUMN IF NOT EXISTS compte_rendu_par_user_id UUID;
