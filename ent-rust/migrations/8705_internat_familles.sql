-- Socle 41, lot I7 : familles prévenues d'un événement (INT-206) et récapitulatif hebdomadaire des sorties (INT-201).
ALTER TABLE ent_internat_evenement ADD COLUMN IF NOT EXISTS famille_prevenue_le TIMESTAMPTZ;
ALTER TABLE ent_internat_evenement ADD COLUMN IF NOT EXISTS famille_prevenue_par_user_id UUID;
ALTER TABLE ent_internat_parametres ADD COLUMN IF NOT EXISTS recap_hebdo_familles BOOLEAN NOT NULL DEFAULT true;
