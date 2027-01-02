-- Socle 23, BUL-464 : la date à laquelle l'obligation de confidentialité (D. 111-11) a été rappelée et acceptée.
ALTER TABLE public.cns_participant ADD COLUMN IF NOT EXISTS confidentialite_le TIMESTAMPTZ;
