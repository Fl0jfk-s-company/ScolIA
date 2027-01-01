-- Socle 30, CH10 (AST-209, AST-244) : tâches mises en observation (fermées sauf pour qui règle l'assistant), à la suite
-- d'une fuite suspectée ou à la main. Le réglage d'automatisme est activé par défaut.
ALTER TABLE public.ent_ia_reglage
    ADD COLUMN IF NOT EXISTS observation_automatique BOOLEAN NOT NULL DEFAULT true;

CREATE TABLE IF NOT EXISTS public.ent_ia_observation (
    etablissement_id  UUID NOT NULL,
    tache_code        TEXT NOT NULL CHECK (tache_code ~ '^[a-z][a-z0-9_.]{1,79}$'),
    origine           TEXT NOT NULL CHECK (origine IN ('signalement', 'manuelle')),
    par_user_id       UUID NOT NULL,
    depuis            TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, tache_code)
);

SELECT ent_rls_poser(ARRAY['ent_ia_observation']);
