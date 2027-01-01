-- 8139 — AS10 : garder la session qui a envoyé chaque geste hors ligne, pour retrouver ceux d'un téléphone perdu ou
-- révoqué. Pas de clé étrangère : la session peut être purgée sans toucher au journal.
ALTER TABLE public.ent_appel_operation ADD COLUMN IF NOT EXISTS session_id UUID;
