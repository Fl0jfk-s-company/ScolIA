-- Messagerie entre collègues : trace de la personne qui a fermé un salon (un salon sans responsable actif peut
-- être fermé par n'importe lequel de ses membres).
ALTER TABLE ent_col_conv ADD COLUMN IF NOT EXISTS ferme_par UUID REFERENCES ent_user (id) ON DELETE SET NULL;
