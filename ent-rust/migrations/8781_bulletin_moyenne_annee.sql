-- Socle 21 (21 V2) : case « Moyenne de l'année sur le dernier bulletin » du réglage des bulletins, cochée par défaut
-- (sans effet sur un bulletin sans note). Additive et rejouable.
ALTER TABLE ent_bul_reglage ADD COLUMN IF NOT EXISTS moyenne_annuelle BOOLEAN NOT NULL DEFAULT true;
