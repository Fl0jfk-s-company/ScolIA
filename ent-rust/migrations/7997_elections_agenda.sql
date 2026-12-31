-- Socle 46, DEM7 (IVD-218) : les dates d'une élection ne s'inscrivent qu'une fois à l'agenda.
ALTER TABLE public.ent_election ADD COLUMN IF NOT EXISTS agenda_le TIMESTAMPTZ;
