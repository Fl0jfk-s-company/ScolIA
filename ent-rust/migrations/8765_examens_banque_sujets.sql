-- Socle 38, EX7 (EXA-180, Q-EX14) : banque de sujets de l'établissement. Un sujet d'une épreuve tenue y entre sur décision de
-- son auteur ou de la gestion ; il y reste consultable cinq ans.
ALTER TABLE public.ent_exa_sujet ADD COLUMN IF NOT EXISTS banque_par UUID;
ALTER TABLE public.ent_exa_sujet ADD COLUMN IF NOT EXISTS banque_le TIMESTAMPTZ;
ALTER TABLE public.ent_exa_sujet DROP CONSTRAINT IF EXISTS ent_exa_sujet_banque_chk;
ALTER TABLE public.ent_exa_sujet ADD CONSTRAINT ent_exa_sujet_banque_chk CHECK ((banque_par IS NULL) = (banque_le IS NULL));
