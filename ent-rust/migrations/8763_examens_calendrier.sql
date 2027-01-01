-- 8763 — Socle 38, EXA-129 : publication du calendrier des épreuves d'une session. Additive et rejouable.
ALTER TABLE public.ent_exa_session ADD COLUMN IF NOT EXISTS calendrier_publie_le TIMESTAMPTZ;
ALTER TABLE public.ent_exa_session ADD COLUMN IF NOT EXISTS calendrier_publie_par UUID;
