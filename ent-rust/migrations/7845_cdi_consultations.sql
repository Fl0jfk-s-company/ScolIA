-- Socle 45, CDI-287 : consultations nominatives du comptoir, gardées 24 heures pour repérer une consultation massive.
CREATE TABLE IF NOT EXISTS public.ent_cdi_consultation (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    acteur_user_id   UUID NOT NULL,
    personne_id      UUID NOT NULL REFERENCES public.ent_personne (id) ON DELETE CASCADE,
    le               TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS ent_cdi_consultation_acteur_idx
    ON public.ent_cdi_consultation (etablissement_id, acteur_user_id, le);
SELECT ent_rls_poser(ARRAY['ent_cdi_consultation']);
