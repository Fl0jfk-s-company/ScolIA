-- Socle 43, PS7 : places réservées par la direction (PSC-131, aucun motif visible) et place libérée proposée à la famille
-- avec un délai (PSC-132). Sans réglage, la place libérée reste attribuée d'office.
ALTER TABLE public.ent_per_activite ADD COLUMN IF NOT EXISTS places_reservees SMALLINT NOT NULL DEFAULT 0 CHECK (places_reservees >= 0);
ALTER TABLE public.ent_per_inscription ADD COLUMN IF NOT EXISTS sur_reserve BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE public.ent_per_inscription ADD COLUMN IF NOT EXISTS propose_jusqu_au DATE;

CREATE TABLE IF NOT EXISTS public.ent_per_reglage_attente (
    etablissement_id UUID PRIMARY KEY,
    delai_jours SMALLINT NOT NULL CHECK (delai_jours BETWEEN 0 AND 30),
    maj_par UUID NOT NULL,
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
SELECT public.ent_rls_poser(ARRAY['ent_per_reglage_attente']);
