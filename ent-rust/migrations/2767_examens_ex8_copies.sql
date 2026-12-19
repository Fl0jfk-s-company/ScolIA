-- 2767 — Socle 38 examens, lot EX8 (allégé) « copies, répartition, anonymat » (`38_EXAMENS.md` §11.3 ; EXA-234, 251, 253, 255, 257).
--
-- 1. `ent_exa_copie` : la copie rendue par un candidat (une seule par candidat). Numéro d'anonymat si l'épreuve est anonyme,
--    correcteur désigné, état : rendue → répartie → corrigée ; « perdue » à tout moment. **Aucune note** : les notes sont au
--    socle 21 (« aucune note hors 21 »).
-- 2. `ent_exa_anonymat_levee` : la levée de l'anonymat d'une épreuve, une seule fois, après correction de toutes les copies.
-- Additive et rejouable ; fonctions à `search_path` fixé ; RLS par `ent_rls_poser` ; aucune colonne JSON.

CREATE TABLE IF NOT EXISTS public.ent_exa_copie (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    epreuve_id UUID NOT NULL,
    candidat_id UUID NOT NULL,
    numero_anonyme TEXT CHECK (numero_anonyme IS NULL OR numero_anonyme ~ '^[0-9]{6}$'),
    etat TEXT NOT NULL DEFAULT 'rendue' CHECK (etat IN ('rendue', 'repartie', 'corrigee', 'perdue')),
    correcteur_id UUID,
    reparti_par UUID,
    reparti_le TIMESTAMPTZ,
    corrigee_le TIMESTAMPTZ,
    perdue_par UUID,
    perdue_le TIMESTAMPTZ,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_copie_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_copie_candidat_uq UNIQUE (etablissement_id, candidat_id),
    CONSTRAINT ent_exa_copie_numero_uq UNIQUE (etablissement_id, epreuve_id, numero_anonyme),
    CONSTRAINT ent_exa_copie_perdue_chk CHECK ((etat = 'perdue') = (perdue_le IS NOT NULL AND perdue_par IS NOT NULL)),
    CONSTRAINT ent_exa_copie_correcteur_chk CHECK ((etat IN ('rendue', 'perdue')) OR correcteur_id IS NOT NULL),
    CONSTRAINT ent_exa_copie_corrigee_chk CHECK ((etat = 'corrigee') = (corrigee_le IS NOT NULL) OR etat = 'perdue'),
    CONSTRAINT ent_exa_copie_epreuve_fk FOREIGN KEY (etablissement_id, epreuve_id)
        REFERENCES public.ent_exa_epreuve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_copie_candidat_fk FOREIGN KEY (etablissement_id, candidat_id)
        REFERENCES public.ent_exa_candidat (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_exa_copie_epreuve_idx ON public.ent_exa_copie (etablissement_id, epreuve_id, correcteur_id);

CREATE TABLE IF NOT EXISTS public.ent_exa_anonymat_levee (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    epreuve_id UUID NOT NULL,
    levee_par UUID NOT NULL,
    levee_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_anonymat_levee_epreuve_uq UNIQUE (etablissement_id, epreuve_id),
    CONSTRAINT ent_exa_anonymat_levee_epreuve_fk FOREIGN KEY (etablissement_id, epreuve_id)
        REFERENCES public.ent_exa_epreuve (etablissement_id, id) ON DELETE RESTRICT
);

-- Copie : le candidat, l'épreuve et le numéro ne changent jamais ; l'état avance (rendue → répartie → corrigée) ; la répartition
-- se refait tant que la copie n'est pas corrigée ; « perdue » est définitif ; jamais supprimée.
CREATE OR REPLACE FUNCTION public.ent_exa_copie_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_epreuve UUID;
    v_anonyme BOOLEAN;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_exa_copie : une copie ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'INSERT' THEN
        SELECT c.epreuve_id, e.anonymat INTO v_epreuve, v_anonyme
          FROM public.ent_exa_candidat c JOIN public.ent_exa_epreuve e ON e.etablissement_id = c.etablissement_id AND e.id = c.epreuve_id
         WHERE c.etablissement_id = NEW.etablissement_id AND c.id = NEW.candidat_id;
        IF v_epreuve IS DISTINCT FROM NEW.epreuve_id THEN
            RAISE EXCEPTION 'ent_exa_copie : le candidat n''appartient pas à cette épreuve' USING ERRCODE = '23514';
        END IF;
        IF (NEW.numero_anonyme IS NOT NULL) <> COALESCE(v_anonyme, false) THEN
            RAISE EXCEPTION 'ent_exa_copie : numéro d''anonymat requis si et seulement si l''épreuve est anonyme' USING ERRCODE = '23514';
        END IF;
        IF NEW.etat <> 'rendue' THEN
            RAISE EXCEPTION 'ent_exa_copie : une copie naît rendue' USING ERRCODE = '23514';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.epreuve_id IS DISTINCT FROM OLD.epreuve_id
       OR NEW.candidat_id IS DISTINCT FROM OLD.candidat_id OR NEW.numero_anonyme IS DISTINCT FROM OLD.numero_anonyme
       OR NEW.cree_par IS DISTINCT FROM OLD.cree_par OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'ent_exa_copie : candidat, épreuve et numéro d''une copie ne changent pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.etat = 'perdue' THEN
        RAISE EXCEPTION 'ent_exa_copie : une copie perdue est définitive' USING ERRCODE = '23514';
    END IF;
    IF OLD.etat = 'corrigee' AND (NEW.etat <> 'corrigee' AND NEW.etat <> 'perdue' OR NEW.correcteur_id IS DISTINCT FROM OLD.correcteur_id) THEN
        RAISE EXCEPTION 'ent_exa_copie : une copie corrigée ne se répartit plus' USING ERRCODE = '23514';
    END IF;
    IF NEW.etat <> OLD.etat AND NOT ((OLD.etat = 'rendue' AND NEW.etat IN ('repartie', 'perdue'))
                                     OR (OLD.etat = 'repartie' AND NEW.etat IN ('corrigee', 'perdue'))
                                     OR (OLD.etat = 'corrigee' AND NEW.etat = 'perdue')) THEN
        RAISE EXCEPTION 'ent_exa_copie : transition d''état impossible' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_copie_garde_trg ON public.ent_exa_copie;
CREATE TRIGGER ent_exa_copie_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_copie
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_copie_garde();

-- Levée de l'anonymat : une fois, seulement si toutes les copies non perdues de l'épreuve sont corrigées ; jamais modifiée.
CREATE OR REPLACE FUNCTION public.ent_exa_anonymat_levee_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP <> 'INSERT' THEN
        RAISE EXCEPTION 'ent_exa_anonymat_levee : la levée de l''anonymat est définitive' USING ERRCODE = '23514';
    END IF;
    IF NOT EXISTS (SELECT 1 FROM public.ent_exa_copie WHERE etablissement_id = NEW.etablissement_id AND epreuve_id = NEW.epreuve_id AND etat <> 'perdue')
       OR EXISTS (SELECT 1 FROM public.ent_exa_copie WHERE etablissement_id = NEW.etablissement_id AND epreuve_id = NEW.epreuve_id AND etat IN ('rendue', 'repartie')) THEN
        RAISE EXCEPTION 'ent_exa_anonymat_levee : toutes les copies doivent être corrigées' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_anonymat_levee_garde_trg ON public.ent_exa_anonymat_levee;
CREATE TRIGGER ent_exa_anonymat_levee_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_anonymat_levee
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_anonymat_levee_garde();

SELECT public.ent_rls_poser(ARRAY['ent_exa_copie', 'ent_exa_anonymat_levee']);
