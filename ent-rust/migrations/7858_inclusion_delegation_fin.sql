-- Socle 35, IN9 : la délégation a une fin (fin d'année scolaire par défaut, modifiable) avec un rappel, et la nature
-- des réunions reste masquée tant que la famille n'a pas coché son accord.
ALTER TABLE public.ent_inc_delegation ADD COLUMN IF NOT EXISTS fin DATE NOT NULL DEFAULT (CURRENT_DATE + 365);
ALTER TABLE public.ent_inc_delegation ADD COLUMN IF NOT EXISTS nature_visible BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE public.ent_inc_delegation ADD COLUMN IF NOT EXISTS rappel_le TIMESTAMPTZ;
