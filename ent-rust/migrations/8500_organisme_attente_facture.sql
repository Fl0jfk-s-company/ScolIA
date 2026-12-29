-- PAY-222 / R-P31 : une somme attendue d'un organisme payeur peut désigner la facture qu'elle règle. Tant qu'elle n'est pas
-- reçue, les relances de la famille ne portent pas sur ce montant.
ALTER TABLE public.ent_pay_organisme_attente
    ADD COLUMN IF NOT EXISTS facture_id UUID REFERENCES public.ent_fac_facture (id);
CREATE INDEX IF NOT EXISTS ent_pay_organisme_facture_idx
    ON public.ent_pay_organisme_attente (etablissement_id, facture_id) WHERE facture_id IS NOT NULL;
