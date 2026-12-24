-- 6943 — Socle 23 : PDF joint au courriel des responsables, et dernière ouverture d'un lien personnel.
-- Additive et rejouable.

-- Réglage de campagne : joindre le PDF au courriel (il est rangé au dossier de l'élève dans tous les cas).
ALTER TABLE public.orn_campagne ADD COLUMN IF NOT EXISTS pdf_courriel BOOLEAN NOT NULL DEFAULT true;

-- Trace de consultation. Elle n'est jamais une information ni une notification.
ALTER TABLE public.orn_lien ADD COLUMN IF NOT EXISTS ouvert_le TIMESTAMPTZ;
