-- 8110 — Socle 49 (paie), RH6 (RHP-275) : délégation d'une échéance à une autre personne. Rejouable.

SELECT public.ent_rh_journal_autoriser('echeance_deleguee');

ALTER TABLE public.ent_rh_echeance
    ADD COLUMN IF NOT EXISTS delegue_a_user_id UUID REFERENCES public.ent_user (id),
    ADD COLUMN IF NOT EXISTS delegue_par_user_id UUID REFERENCES public.ent_user (id),
    ADD COLUMN IF NOT EXISTS delegue_le TIMESTAMPTZ;
