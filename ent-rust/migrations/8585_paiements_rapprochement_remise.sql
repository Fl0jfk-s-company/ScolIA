-- Socle 25, lot P5 : un crédit unique qui encaisse tout un bordereau de chèques se rapproche de la remise elle-même.
-- Additive et rejouable : le type d'objet « remise » s'ajoute aux rapprochements.

ALTER TABLE public.ent_fin_rapprochement DROP CONSTRAINT IF EXISTS ent_fin_rapprochement_objet_type_check;
ALTER TABLE public.ent_fin_rapprochement ADD CONSTRAINT ent_fin_rapprochement_objet_type_check
    CHECK (objet_type IN ('prelevement', 'reglement', 'remise', 'frais_bancaires', 'autre'));
ALTER TABLE public.ent_fin_rapprochement DROP CONSTRAINT IF EXISTS ent_fin_rapprochement_objet_chk;
ALTER TABLE public.ent_fin_rapprochement ADD CONSTRAINT ent_fin_rapprochement_objet_chk CHECK (
    (objet_type IN ('prelevement', 'reglement', 'remise') AND objet_id IS NOT NULL) OR objet_type IN ('frais_bancaires', 'autre'));
-- Un bordereau n'est crédité qu'une fois.
CREATE UNIQUE INDEX IF NOT EXISTS ent_fin_rapprochement_remise_vivant_uq
    ON public.ent_fin_rapprochement (etablissement_id, objet_id) WHERE annule_le IS NULL AND objet_type = 'remise';
