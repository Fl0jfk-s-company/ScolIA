-- Socle 25, R-P28 : pourquoi un remboursement demande une seconde personne, et à partir de quand il peut partir.
-- `iban_recent` : IBAN enregistré depuis moins de 30 jours, remise possible 48 h après la première validation.
-- `cumul` : avec les autres remboursements des 30 derniers jours, le seuil est dépassé. Colonnes facultatives, rejouable.
ALTER TABLE public.ent_pay_remboursement
    ADD COLUMN IF NOT EXISTS second_regard_motif TEXT,
    ADD COLUMN IF NOT EXISTS remise_possible_le TIMESTAMPTZ;
ALTER TABLE public.ent_pay_remboursement DROP CONSTRAINT IF EXISTS ent_pay_remboursement_second_regard_chk;
ALTER TABLE public.ent_pay_remboursement ADD CONSTRAINT ent_pay_remboursement_second_regard_chk CHECK (
    second_regard_motif IS NULL OR second_regard_motif IN ('montant', 'cumul', 'iban_recent'));
