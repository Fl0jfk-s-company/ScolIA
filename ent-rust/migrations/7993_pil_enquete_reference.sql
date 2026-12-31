-- Socle 47, PI6 (R-PI44) : la date de référence d'une enquête est figée à l'ouverture ; les mouvements postérieurs se lisent à part.
ALTER TABLE public.pil_enquete_campagne ADD COLUMN IF NOT EXISTS date_reference DATE;
