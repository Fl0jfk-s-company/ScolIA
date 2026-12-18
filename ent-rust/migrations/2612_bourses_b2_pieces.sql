-- 2612 — Socle 26, lot B2 : pièces justificatives d'un dossier de bourse. Additive et rejouable ; RLS posée.
--
-- Une pièce est un lien (en ajout seul) entre un dossier et un document de l'élève (socle 7, `ent_eleve_document`) : le fichier
-- reste dans le tiroir de l'élève, avec ses droits. Le document doit être celui du même élève que le dossier. Un document ne se
-- joint qu'une fois par dossier. Le retrait d'une pièce est un second geste daté (`retire_le`), jamais une suppression.

CREATE TABLE IF NOT EXISTS public.brs_piece (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    dossier_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    document_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('avis_imposition', 'justificatif_domicile', 'attestation_allocations', 'rib', 'decision_precedente', 'autre')),
    depose_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_par UUID,
    retire_le TIMESTAMPTZ,
    CONSTRAINT brs_piece_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT brs_piece_doc_uq UNIQUE (etablissement_id, dossier_id, document_id),
    CONSTRAINT brs_piece_dossier_fk FOREIGN KEY (etablissement_id, dossier_id)
        REFERENCES public.brs_dossier (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT brs_piece_retrait_ck CHECK ((retire_le IS NULL) = (retire_par IS NULL))
);
CREATE INDEX IF NOT EXISTS brs_piece_dossier_idx ON public.brs_piece (etablissement_id, dossier_id);

-- Ni suppression, ni changement du lien ; seul le retrait (une fois) se pose.
CREATE OR REPLACE FUNCTION public.brs_piece_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'brs_piece : une pièce ne s''efface pas (retirez-la)' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.dossier_id IS DISTINCT FROM OLD.dossier_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id
       OR NEW.document_id IS DISTINCT FROM OLD.document_id OR NEW.nature IS DISTINCT FROM OLD.nature
       OR NEW.depose_par IS DISTINCT FROM OLD.depose_par OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'brs_piece : le lien d''une pièce ne change pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.retire_le IS NOT NULL THEN
        RAISE EXCEPTION 'brs_piece : une pièce retirée ne change plus' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS brs_piece_garde ON public.brs_piece;
CREATE TRIGGER brs_piece_garde BEFORE UPDATE OR DELETE ON public.brs_piece
    FOR EACH ROW EXECUTE FUNCTION public.brs_piece_garde();

SELECT ent_rls_poser(ARRAY['brs_piece']);
