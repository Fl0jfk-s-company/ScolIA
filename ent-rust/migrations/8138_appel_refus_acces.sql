-- 8138 — Socle 12, AS0 : trace des refus d'accès à un appel (un professeur hors de ses groupes, une énumération), pour
-- alerter la vie scolaire quand ils se répètent. Aucune donnée d'élève ; purge à trois mois.
CREATE TABLE IF NOT EXISTS public.ent_appel_refus (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    user_id UUID NOT NULL,
    appel_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS ent_appel_refus_recents_idx ON public.ent_appel_refus (etablissement_id, cree_le);
SELECT public.ent_rls_poser(ARRAY['ent_appel_refus']);
