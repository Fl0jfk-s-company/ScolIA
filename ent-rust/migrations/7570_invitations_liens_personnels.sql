-- 7570 — Invitations à un événement : lien personnel à la place de l'identification par nom et date de naissance.
-- Seule l'empreinte du jeton est gardée ; le lien expire à la fin de l'événement et peut être annulé. `email` :
-- adresse d'un invité saisi à la main (pour un élève, les adresses des responsables sont lues à l'envoi).
ALTER TABLE public.ent_inv_invite
    ADD COLUMN IF NOT EXISTS email TEXT,
    ADD COLUMN IF NOT EXISTS lien_hash TEXT,
    ADD COLUMN IF NOT EXISTS lien_expire_le TIMESTAMPTZ;
CREATE UNIQUE INDEX IF NOT EXISTS ent_inv_invite_lien_uq
    ON public.ent_inv_invite (etablissement_id, lien_hash) WHERE lien_hash IS NOT NULL;
