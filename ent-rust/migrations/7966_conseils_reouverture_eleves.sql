-- Socle 23, lot B4 (BUL-170) : élèves concernés par la réouverture d'un conseil tenu. Additive et rejouable.
ALTER TABLE public.cns_conseil ADD COLUMN IF NOT EXISTS rouvert_eleves UUID[] NOT NULL DEFAULT '{}';
