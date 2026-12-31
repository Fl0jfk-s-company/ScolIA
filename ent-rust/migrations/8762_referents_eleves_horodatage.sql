-- DEM4 : la table des élèves référents (7996) n'avait que des dates ; le registre des données exige un horodatage.
ALTER TABLE public.ent_referent_eleve ADD COLUMN IF NOT EXISTS cree_le TIMESTAMPTZ NOT NULL DEFAULT now();
