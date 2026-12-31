-- 8201 — Rencontres parents-professeurs : savoir qu'une soirée se tient en visio (socle 33, VI9 : le bouton
-- « Rejoindre » des applis familles). Additive, rejouable.
ALTER TABLE ent_rencontre ADD COLUMN IF NOT EXISTS en_visio BOOLEAN NOT NULL DEFAULT false;
