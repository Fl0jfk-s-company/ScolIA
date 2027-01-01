-- Socle 45, BIB6 (CDI-198, R-CDI10) : alerte à la vie scolaire quand un élève attendu au CDI n'est pas arrivé.
-- Réglable par établissement (active par défaut, 10 minutes).
ALTER TABLE public.ent_cdi_parametres ADD COLUMN IF NOT EXISTS alerte_non_arrive BOOLEAN NOT NULL DEFAULT true;
ALTER TABLE public.ent_cdi_parametres ADD COLUMN IF NOT EXISTS non_arrive_minutes SMALLINT NOT NULL DEFAULT 10
    CHECK (non_arrive_minutes BETWEEN 1 AND 60);
ALTER TABLE public.ent_cdi_venue ADD COLUMN IF NOT EXISTS alerte_le TIMESTAMPTZ;
