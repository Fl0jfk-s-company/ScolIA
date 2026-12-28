-- 7273 — Socle 27, R-RG22 : trois précautions sur le journal des effacements. Additive et rejouable. Aucune donnée n'est touchée.

-- `temoin_le` (ligne de toute la base) : un témoin a été posé dans le stockage. S'il n'y est plus, ce n'est pas le bon stockage.
-- `verifie_le` : dernière comparaison réussie avec le journal, pour toute la base ou pour l'établissement.
ALTER TABLE public.cons_rejeu_etat
    ADD COLUMN IF NOT EXISTS temoin_le TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS verifie_le TIMESTAMPTZ;

-- `confirme_le` : la validation de l'effacement a été écrite au journal. `annule` : événement écrit au journal, jamais validé.
ALTER TABLE public.cons_journal_effacement ADD COLUMN IF NOT EXISTS confirme_le TIMESTAMPTZ;
ALTER TABLE public.cons_journal_effacement DROP CONSTRAINT IF EXISTS cons_journal_effacement_nature_check;
ALTER TABLE public.cons_journal_effacement ADD CONSTRAINT cons_journal_effacement_nature_check
    CHECK (nature IN ('compte', 'etablissement', 'annule'));
