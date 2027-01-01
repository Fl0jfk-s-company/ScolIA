-- 25 P13 : l'échéancier fixé par la commission de surendettement devient un plan (imposé, sans signature de la famille) et un
-- effacement passe les factures gelées en perte, sans toucher aux échéances postérieures à la recevabilité.
ALTER TABLE public.ent_pay_plan ADD COLUMN IF NOT EXISTS surendettement_id UUID REFERENCES public.ent_pay_surendettement (id);

ALTER TABLE public.ent_pay_plan DROP CONSTRAINT IF EXISTS ent_pay_plan_actif_signe_chk;
ALTER TABLE public.ent_pay_plan ADD CONSTRAINT ent_pay_plan_actif_signe_chk
    CHECK (statut NOT IN ('actif', 'revocation_proposee', 'termine') OR signe_le IS NOT NULL OR surendettement_id IS NOT NULL);

-- La commission peut étaler jusqu'à sept ans ; le plan amiable reste limité à trois.
ALTER TABLE public.ent_pay_plan DROP CONSTRAINT IF EXISTS ent_pay_plan_nb_echeances_check;
ALTER TABLE public.ent_pay_plan DROP CONSTRAINT IF EXISTS ent_pay_plan_nb_chk;
ALTER TABLE public.ent_pay_plan ADD CONSTRAINT ent_pay_plan_nb_chk
    CHECK (nb_echeances >= 1 AND nb_echeances <= CASE WHEN surendettement_id IS NULL THEN 36 ELSE 84 END);

-- Date de recevabilité quand la perte vient d'un effacement : seules les échéances jusqu'à cette date sont perdues.
ALTER TABLE public.ent_pay_creance_perte ADD COLUMN IF NOT EXISTS recevabilite DATE;
