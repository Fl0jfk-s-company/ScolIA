-- 8456 — CDI-195, 196 : un élève réserve sa place sur un créneau d'accueil. Le créneau dit s'il est réservable.
-- Additive et rejouable.
ALTER TABLE public.ent_cdi_creneau ADD COLUMN IF NOT EXISTS reservable BOOLEAN NOT NULL DEFAULT true;
ALTER TABLE public.ent_cdi_venue DROP CONSTRAINT IF EXISTS ent_cdi_venue_source_chk;
ALTER TABLE public.ent_cdi_venue ADD CONSTRAINT ent_cdi_venue_source_chk
    CHECK (source IN ('envoi_vs', 'spontane', 'reservation'));
