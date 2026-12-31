-- Socle 51, lot PBA12 (PBA-256, S-5112) : date du rappel de campagne SOLTéA à la direction. Le calendrier officiel change
-- chaque année : l'établissement la règle ; à défaut, le 1er avril de l'année de la campagne.
ALTER TABLE public.ent_taxe_apprentissage_habilitation ADD COLUMN IF NOT EXISTS rappel_le DATE;
