-- 2613 — Socle 26, lot B4 : échéances de versement d'une bourse à la famille. Additive et rejouable ; RLS posée.
--
-- Un accord en mode `famille` se verse en trois échéances, une par trimestre (docs/socles/26_BOURSES.md §3 bis). Les échéances sont
-- générées une fois par dossier ; le versement d'une échéance est un geste daté, avec une référence (virement, chèque) ;
-- une échéance versée est définitive. Aucune suppression.

CREATE TABLE IF NOT EXISTS public.brs_echeance (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    dossier_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    trimestre SMALLINT NOT NULL CHECK (trimestre BETWEEN 1 AND 3),
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0),
    statut TEXT NOT NULL DEFAULT 'prevue' CHECK (statut IN ('prevue', 'versee', 'annulee')),
    versee_le DATE,
    reference_versement TEXT CHECK (reference_versement IS NULL OR length(reference_versement) BETWEEN 1 AND 80),
    versee_par UUID,
    genere_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT brs_echeance_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT brs_echeance_trimestre_uq UNIQUE (etablissement_id, dossier_id, trimestre),
    CONSTRAINT brs_echeance_dossier_fk FOREIGN KEY (etablissement_id, dossier_id)
        REFERENCES public.brs_dossier (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT brs_echeance_versement_ck CHECK ((statut = 'versee') = (versee_le IS NOT NULL AND versee_par IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS brs_echeance_dossier_idx ON public.brs_echeance (etablissement_id, dossier_id);

-- Ni suppression, ni changement de l'identité ou du montant ; `prevue` → `versee` ou `annulee`, puis plus rien.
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
       OR NEW.genere_par IS DISTINCT FROM OLD.genere_par OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'brs_echeance : identité et montant figés' USING ERRCODE = '23514';
    END IF;
    IF OLD.statut <> 'prevue' THEN
        RAISE EXCEPTION 'brs_echeance : une échéance versée ou annulée ne change plus' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS brs_echeance_garde ON public.brs_echeance;
CREATE TRIGGER brs_echeance_garde BEFORE UPDATE OR DELETE ON public.brs_echeance
    FOR EACH ROW EXECUTE FUNCTION public.brs_echeance_garde();

SELECT ent_rls_poser(ARRAY['brs_echeance']);
