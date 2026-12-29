-- Fiche 52, N2 : un fait grave peut être créé depuis un incident ou une situation de harcèlement (lien gardé), et les
-- types d'incident « à vérifier » sont réglables. NULL : défaut déduit du code (violence, agression, arme, etc.).
ALTER TABLE public.ent_prev_fait_grave
    ADD COLUMN IF NOT EXISTS source_type TEXT CHECK (source_type IS NULL OR source_type IN ('incident', 'situation')),
    ADD COLUMN IF NOT EXISTS source_id UUID;

CREATE UNIQUE INDEX IF NOT EXISTS ent_prev_fait_grave_source_uq
    ON public.ent_prev_fait_grave (etablissement_id, source_type, source_id) WHERE source_id IS NOT NULL;

ALTER TABLE public.ent_incident_type ADD COLUMN IF NOT EXISTS fait_grave_a_verifier BOOLEAN;
