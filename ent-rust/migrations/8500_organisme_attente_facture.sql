-- PAY-222 / R-P31 : une somme attendue d'un organisme payeur peut désigner la facture qu'elle règle. Tant qu'elle n'est pas
-- reçue, les relances de la famille ne portent pas sur ce montant.
ALTER TABLE public.ent_pay_organisme_attente
    ADD COLUMN IF NOT EXISTS facture_id UUID REFERENCES public.ent_fac_facture (id);
CREATE INDEX IF NOT EXISTS ent_pay_organisme_facture_idx
    ON public.ent_pay_organisme_attente (etablissement_id, facture_id) WHERE facture_id IS NOT NULL;

-- Garde de 5516 : les champs propres à une table se lisaient aussi pour les autres (« record "old" has no field »), ce qui
-- empêchait de marquer une somme reçue et de finir une nomination de régisseur. Un bloc par table.
CREATE OR REPLACE FUNCTION public.ent_pay_p14_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION '% : suppression interdite', TG_TABLE_NAME USING ERRCODE = '23514';
    END IF;
    IF TG_TABLE_NAME = 'ent_pay_regie_versement' THEN
        RAISE EXCEPTION 'ent_pay_regie_versement : ajout seul' USING ERRCODE = '23514';
    ELSIF TG_TABLE_NAME = 'ent_pay_transmission_comptable' THEN
        IF OLD.statut <> 'proposee' THEN
            RAISE EXCEPTION 'ent_pay_transmission_comptable : une décision prise ne change plus' USING ERRCODE = '23514';
        END IF;
    ELSIF TG_TABLE_NAME = 'ent_pay_regie_nomination' THEN
        IF OLD.fin IS NOT NULL OR NEW.regisseur_id <> OLD.regisseur_id
            OR NEW.agrement_par <> OLD.agrement_par OR NEW.debut <> OLD.debut THEN
            RAISE EXCEPTION 'ent_pay_regie_nomination : seule la fin de nomination se pose' USING ERRCODE = '23514';
        END IF;
    ELSIF TG_TABLE_NAME = 'ent_pay_organisme_attente' THEN
        IF OLD.recu_le IS NOT NULL OR NEW.montant_centimes <> OLD.montant_centimes OR NEW.organisme <> OLD.organisme
            OR NEW.facture_id IS DISTINCT FROM OLD.facture_id THEN
            RAISE EXCEPTION 'ent_pay_organisme_attente : seule la réception se pose, une fois' USING ERRCODE = '23514';
        END IF;
    END IF;
    RETURN NEW;
END $$;
