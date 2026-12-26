-- EQ093 : un motif d'absence dit s'il faut une pièce, et jusqu'à combien de jours on s'en passe.
ALTER TABLE ent_asd_motif ADD COLUMN IF NOT EXISTS piece_demandee BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE ent_asd_motif ADD COLUMN IF NOT EXISTS sans_piece_jours SMALLINT NOT NULL DEFAULT 0 CHECK (sans_piece_jours BETWEEN 0 AND 60);
