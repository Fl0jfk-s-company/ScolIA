-- Montée d'année : une classe choisie à la main garde l'origine « montee » (l'annulation de la
-- montée la retire avec le reste) mais est marquée, pour qu'un réimport ne l'efface pas.
ALTER TABLE ent_affectation ADD COLUMN IF NOT EXISTS choisie_a_la_main BOOLEAN NOT NULL DEFAULT false;
