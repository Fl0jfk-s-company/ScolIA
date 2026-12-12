-- 2523 — Socle 26, lot B4 : versement de la bourse à la famille en trois échéances trimestrielles (§3 bis).
-- Additive et rejouable ; RLS posée.
--
-- - `brs_echeance` : une échéance par trimestre (1 à 3) d'un dossier accordé en mode `famille`. Montants fixés par la base à
--   l'accord (même répartition que `bourses_b1::trimestres` : le reliquat de centimes va au premier trimestre) ; jamais recalculés.
--   `prevue` devient `versee` (date, référence de virement, auteur) ou `annulee` ; ces deux états sont définitifs.
-- - L'accord d'un dossier en mode `famille` crée ses trois échéances ; l'annulation d'un dossier accordé annule celles qui sont
--   encore prévues (une échéance déjà versée reste en l'état : sa reprise relève de la comptabilité).
-- - Le mode `deduction` ne crée aucune échéance : la bourse se déduit de la facture (B3).

CREATE TABLE IF NOT EXISTS public.brs_echeance (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    dossier_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    trimestre SMALLINT NOT NULL CHECK (trimestre BETWEEN 1 AND 3),
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes BETWEEN 1 AND 500000),
    statut TEXT NOT NULL DEFAULT 'prevue' CHECK (statut IN ('prevue', 'versee', 'annulee')),
    versee_le DATE,
    reference_versement TEXT CHECK (reference_versement IS NULL OR (char_length(btrim(reference_versement)) BETWEEN 1 AND 60 AND reference_versement !~ '[\r\n]')),
    versee_par UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT brs_echeance_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT brs_echeance_trimestre_uq UNIQUE (etablissement_id, dossier_id, trimestre),
    CONSTRAINT brs_echeance_dossier_fk FOREIGN KEY (etablissement_id, dossier_id)
        REFERENCES public.brs_dossier (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT brs_echeance_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT brs_echeance_versement_ck CHECK (
        (statut = 'versee' AND versee_le IS NOT NULL AND reference_versement IS NOT NULL AND versee_par IS NOT NULL)
        OR (statut IN ('prevue', 'annulee') AND versee_le IS NULL AND reference_versement IS NULL AND versee_par IS NULL)
    )
);
CREATE INDEX IF NOT EXISTS brs_echeance_statut_idx ON public.brs_echeance (etablissement_id, statut, trimestre);
CREATE INDEX IF NOT EXISTS brs_echeance_eleve_idx ON public.brs_echeance (etablissement_id, eleve_id);

CREATE OR REPLACE FUNCTION public.brs_echeance_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'brs_echeance : une échéance ne s''efface pas' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.dossier_id IS DISTINCT FROM OLD.dossier_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id
       OR NEW.trimestre IS DISTINCT FROM OLD.trimestre OR NEW.montant_centimes IS DISTINCT FROM OLD.montant_centimes
       OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'brs_echeance : le dossier, le trimestre et le montant ne changent pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.statut <> 'prevue' AND NEW IS DISTINCT FROM OLD THEN
        RAISE EXCEPTION 'brs_echeance : une échéance versée ou annulée ne change plus' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS brs_echeance_garde ON public.brs_echeance;
CREATE TRIGGER brs_echeance_garde BEFORE UPDATE OR DELETE ON public.brs_echeance
    FOR EACH ROW EXECUTE FUNCTION public.brs_echeance_garde();

-- L'accord crée les trois échéances (mode famille) ; l'annulation d'un dossier accordé annule celles qui restent prévues.
CREATE OR REPLACE FUNCTION public.brs_dossier_echeances() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    t BIGINT;
BEGIN
    IF NEW.statut = 'accordee' AND OLD.statut IS DISTINCT FROM 'accordee' AND NEW.mode_versement = 'famille' THEN
        t := NEW.montant_annuel_centimes / 3;
        INSERT INTO public.brs_echeance (id, etablissement_id, dossier_id, eleve_id, trimestre, montant_centimes)
        SELECT gen_random_uuid(), NEW.etablissement_id, NEW.id, NEW.eleve_id, q.n,
               CASE WHEN q.n = 1 THEN NEW.montant_annuel_centimes - 2 * t ELSE t END
          FROM generate_series(1, 3) AS q(n)
         WHERE (CASE WHEN q.n = 1 THEN NEW.montant_annuel_centimes - 2 * t ELSE t END) >= 1
        ON CONFLICT (etablissement_id, dossier_id, trimestre) DO NOTHING;
    ELSIF NEW.statut = 'annulee' AND OLD.statut = 'accordee' THEN
        UPDATE public.brs_echeance SET statut = 'annulee'
         WHERE etablissement_id = NEW.etablissement_id AND dossier_id = NEW.id AND statut = 'prevue';
    END IF;
    RETURN NULL;
END;
$$;
DROP TRIGGER IF EXISTS brs_dossier_echeances ON public.brs_dossier;
CREATE TRIGGER brs_dossier_echeances AFTER UPDATE ON public.brs_dossier
    FOR EACH ROW EXECUTE FUNCTION public.brs_dossier_echeances();

-- Reprise des dossiers déjà accordés en mode famille avant ce lot (idempotente).
INSERT INTO public.brs_echeance (id, etablissement_id, dossier_id, eleve_id, trimestre, montant_centimes)
SELECT gen_random_uuid(), d.etablissement_id, d.id, d.eleve_id, q.n,
       CASE WHEN q.n = 1 THEN d.montant_annuel_centimes - 2 * (d.montant_annuel_centimes / 3) ELSE d.montant_annuel_centimes / 3 END
  FROM public.brs_dossier d CROSS JOIN generate_series(1, 3) AS q(n)
 WHERE d.statut = 'accordee' AND d.mode_versement = 'famille'
   AND (CASE WHEN q.n = 1 THEN d.montant_annuel_centimes - 2 * (d.montant_annuel_centimes / 3) ELSE d.montant_annuel_centimes / 3 END) >= 1
ON CONFLICT (etablissement_id, dossier_id, trimestre) DO NOTHING;

SELECT ent_rls_poser(ARRAY['brs_echeance']);
