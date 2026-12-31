-- Socle 46, DEM5 : la règle des délégations à la commission permanente (R421-22 du code de l'éducation) vaut pour les
-- établissements publics ; un établissement privé sous contrat, dont les statuts diffèrent, peut l'éteindre sur son conseil.
ALTER TABLE public.ent_instance ADD COLUMN IF NOT EXISTS delegations_libres BOOLEAN NOT NULL DEFAULT false;
