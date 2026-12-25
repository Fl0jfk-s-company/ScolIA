-- 5512 — Socle 25, lot P9 : porte-monnaie de cantine (PAY-205 à PAY-208 ; R-F20, R-P24, S-177).
--
-- * `ent_fin_porte_monnaie` : un porte-monnaie par élève et par catégorie (cantine), rattaché au foyer payeur ; le solde n'est
--   **jamais stocké** (somme des mouvements : pas de dérive possible) ;
-- * `ent_fin_porte_monnaie_mouvement` : ajout seul ; recharge (+), débit à la consommation (−), contre-passation (signe opposé) ;
--   un seul débit par passage au self (rejeu sans effet), une seule contre-passation par mouvement ;
-- * `ent_fin_porte_monnaie_tarif` : prix du repas par type d'activité, fixé par l'établissement.
-- **Aucun refus de repas** : le plancher n'est qu'un seuil d'alerte ; le débit s'inscrit toujours (R-F20).
-- Aucun JSON métier (D-036) ; aucun `ON DELETE CASCADE` ; RLS par `ent_rls_poser` ; règle 38 : fin de tableau.

CREATE TABLE IF NOT EXISTS public.ent_fin_porte_monnaie (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL REFERENCES public.ent_eleve (id),
    foyer_id UUID NOT NULL REFERENCES public.ent_foyer (id),
    categorie TEXT NOT NULL DEFAULT 'cantine' CHECK (categorie IN ('cantine')),
    seuil_bas_centimes BIGINT NOT NULL DEFAULT 500 CHECK (seuil_bas_centimes BETWEEN 0 AND 100000),
    plancher_centimes BIGINT NOT NULL DEFAULT -1000 CHECK (plancher_centimes BETWEEN -100000 AND 0),
    ouvert_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    ouvert_par UUID,
    ferme_le TIMESTAMPTZ,
    CONSTRAINT ent_fin_porte_monnaie_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_fin_porte_monnaie_eleve_uq UNIQUE (etablissement_id, eleve_id, categorie)
);
CREATE INDEX IF NOT EXISTS ent_fin_porte_monnaie_foyer_idx ON public.ent_fin_porte_monnaie (etablissement_id, foyer_id);

CREATE TABLE IF NOT EXISTS public.ent_fin_porte_monnaie_mouvement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    porte_monnaie_id UUID NOT NULL,
    numero TEXT NOT NULL CHECK (numero ~ '^M[0-9]{6,}$'),
    nature TEXT NOT NULL CHECK (nature IN ('recharge', 'debit', 'contre_passation')),
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes <> 0 AND abs(montant_centimes) <= 100000000),
    jour DATE NOT NULL,
    moyen TEXT CHECK (moyen IS NULL OR moyen IN ('especes', 'cheque', 'virement', 'cb', 'autre')),
    reference TEXT CHECK (reference IS NULL OR char_length(reference) <= 80),
    passage_id UUID,
    contre_passe_id UUID,
    motif TEXT CHECK (motif IS NULL OR char_length(motif) BETWEEN 5 AND 500),
    par UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_fin_pm_mvt_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_fin_pm_mvt_numero_uq UNIQUE (etablissement_id, numero),
    CONSTRAINT ent_fin_pm_mvt_pm_fk FOREIGN KEY (etablissement_id, porte_monnaie_id)
        REFERENCES public.ent_fin_porte_monnaie (etablissement_id, id),
    CONSTRAINT ent_fin_pm_mvt_contre_fk FOREIGN KEY (etablissement_id, contre_passe_id)
        REFERENCES public.ent_fin_porte_monnaie_mouvement (etablissement_id, id),
    CONSTRAINT ent_fin_pm_mvt_forme_chk CHECK (
        (nature = 'recharge' AND montant_centimes > 0 AND moyen IS NOT NULL AND passage_id IS NULL AND contre_passe_id IS NULL)
        OR (nature = 'debit' AND montant_centimes < 0 AND passage_id IS NOT NULL AND contre_passe_id IS NULL)
        OR (nature = 'contre_passation' AND contre_passe_id IS NOT NULL AND motif IS NOT NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_fin_pm_mvt_debit_passage_uq
    ON public.ent_fin_porte_monnaie_mouvement (etablissement_id, passage_id) WHERE nature = 'debit';
CREATE UNIQUE INDEX IF NOT EXISTS ent_fin_pm_mvt_contre_uq
    ON public.ent_fin_porte_monnaie_mouvement (etablissement_id, contre_passe_id) WHERE contre_passe_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS ent_fin_pm_mvt_pm_idx
    ON public.ent_fin_porte_monnaie_mouvement (etablissement_id, porte_monnaie_id, cree_le DESC);

CREATE TABLE IF NOT EXISTS public.ent_fin_porte_monnaie_tarif (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    kind TEXT NOT NULL CHECK (kind IN ('midi', 'soir', 'etude', 'garderie', 'autre')),
    tarif_centimes BIGINT NOT NULL CHECK (tarif_centimes BETWEEN 0 AND 100000),
    modifie_par UUID,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, kind)
);

-- Contre-passation : même porte-monnaie, montant exactement opposé (jamais de recharge d'un autre élève).
CREATE OR REPLACE FUNCTION public.ent_fin_pm_mvt_coherence() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE o public.ent_fin_porte_monnaie_mouvement%ROWTYPE;
BEGIN
    IF NEW.nature = 'contre_passation' THEN
        SELECT * INTO o FROM public.ent_fin_porte_monnaie_mouvement
         WHERE etablissement_id = NEW.etablissement_id AND id = NEW.contre_passe_id;
        IF NOT FOUND OR o.nature = 'contre_passation' OR o.porte_monnaie_id <> NEW.porte_monnaie_id
           OR NEW.montant_centimes <> -o.montant_centimes THEN
            RAISE EXCEPTION 'contre-passation incohérente : même porte-monnaie, montant opposé, jamais d''une contre-passation';
        END IF;
    END IF;
    RETURN NEW;
END $$;
DROP TRIGGER IF EXISTS ent_fin_pm_mvt_coherence_trg ON public.ent_fin_porte_monnaie_mouvement;
CREATE TRIGGER ent_fin_pm_mvt_coherence_trg BEFORE INSERT ON public.ent_fin_porte_monnaie_mouvement
    FOR EACH ROW EXECUTE FUNCTION public.ent_fin_pm_mvt_coherence();

DROP TRIGGER IF EXISTS ent_fin_pm_mvt_ajout_seul_trg ON public.ent_fin_porte_monnaie_mouvement;
CREATE TRIGGER ent_fin_pm_mvt_ajout_seul_trg BEFORE UPDATE OR DELETE ON public.ent_fin_porte_monnaie_mouvement
    FOR EACH ROW EXECUTE FUNCTION public.ent_fin_recu_ajout_seul();

SELECT public.ent_rls_poser(ARRAY['ent_fin_porte_monnaie', 'ent_fin_porte_monnaie_mouvement', 'ent_fin_porte_monnaie_tarif']);
