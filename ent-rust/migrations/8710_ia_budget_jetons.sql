-- Socle 30, CH11 (AST-285) : budget de jetons par personne et par jour, en plus du nombre de demandes. 0 = pas de limite.
ALTER TABLE public.ent_ia_reglage
    ADD COLUMN IF NOT EXISTS budget_jetons_personne_jour INTEGER NOT NULL DEFAULT 200000
    CHECK (budget_jetons_personne_jour BETWEEN 0 AND 10000000);
