-- 8102 — Effacement de surendettement : décideur différent de celui qui a ouvert la procédure (le même compte en base ; le
-- même individu au service). Les décisions passées ne sont pas reprises.
ALTER TABLE public.ent_pay_surendettement DROP CONSTRAINT IF EXISTS ent_pay_surendettement_effacement_chk;
ALTER TABLE public.ent_pay_surendettement ADD CONSTRAINT ent_pay_surendettement_effacement_chk
    CHECK (statut <> 'efface' OR decision_par IS DISTINCT FROM ouvert_par) NOT VALID;
