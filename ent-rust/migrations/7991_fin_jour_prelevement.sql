-- Socle 25 : jour de prélèvement de l'établissement (0 = le jour de l'échéance).
ALTER TABLE public.ent_fin_parametres
    ADD COLUMN IF NOT EXISTS jour_prelevement SMALLINT NOT NULL DEFAULT 0 CHECK (jour_prelevement BETWEEN 0 AND 28);
