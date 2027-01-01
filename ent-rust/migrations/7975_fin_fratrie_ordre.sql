-- Socle 24, lot F8 (FD-22, FAC-132, S-164) : qui est « premier enfant » d'une fratrie. L'aîné par défaut. Additive et rejouable.
ALTER TABLE public.ent_fin_parametres
    ADD COLUMN IF NOT EXISTS fratrie_ordre TEXT NOT NULL DEFAULT 'aine'
        CHECK (fratrie_ordre IN ('aine', 'cadet', 'anciennete'));
