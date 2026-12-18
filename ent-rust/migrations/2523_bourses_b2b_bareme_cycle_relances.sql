-- 2523 — Socle 26, lot B2b : barème par campagne, cycle de l'accord et relances sur dossiers incomplets
-- (`docs/socles/26_BOURSES.md` §3 bis et §6). Additive et rejouable ; RLS posée.
--
-- - `brs_bareme` : montant annuel (et plafond de ressources indicatif) par campagne, cycle (collège : échelons 1 à 3 ; lycée :
--   1 à 6) et échelon. Modifiable tant que la campagne est ouverte, jamais supprimé. Le montant d'un accord se lit sur
--   l'accord, jamais sur le barème : modifier le barème ne change aucun accord passé.
-- - `brs_dossier.cycle` : cycle retenu à l'accord (nul pour les accords antérieurs). Le collège ne dépasse pas l'échelon 3.
-- - `brs_relance` : trace d'une relance envoyée aux responsables d'un dossier incomplet. Ajout seul, aucune suppression ;
--   la relance ne dit jamais quelle pièce manque ni pourquoi (le texte du message est neutre).

CREATE TABLE IF NOT EXISTS public.brs_bareme (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    cycle TEXT NOT NULL CHECK (cycle IN ('college', 'lycee')),
    echelon SMALLINT NOT NULL CHECK (echelon BETWEEN 1 AND 6),
    montant_annuel_centimes BIGINT NOT NULL CHECK (montant_annuel_centimes BETWEEN 1 AND 500000),
    plafond_ressources_centimes BIGINT CHECK (plafond_ressources_centimes IS NULL OR plafond_ressources_centimes BETWEEN 1 AND 100000000),
    pose_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT brs_bareme_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT brs_bareme_ligne_uq UNIQUE (etablissement_id, campagne_id, cycle, echelon),
    CONSTRAINT brs_bareme_campagne_fk FOREIGN KEY (etablissement_id, campagne_id)
        REFERENCES public.brs_campagne (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT brs_bareme_cycle_ck CHECK (cycle = 'lycee' OR echelon <= 3)
);

CREATE OR REPLACE FUNCTION public.brs_bareme_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'brs_bareme : une ligne de barème ne s''efface pas' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'UPDATE' AND (NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.campagne_id IS DISTINCT FROM OLD.campagne_id OR NEW.cycle IS DISTINCT FROM OLD.cycle
       OR NEW.echelon IS DISTINCT FROM OLD.echelon OR NEW.cree_le IS DISTINCT FROM OLD.cree_le) THEN
        RAISE EXCEPTION 'brs_bareme : campagne, cycle et échelon ne changent pas' USING ERRCODE = '23514';
    END IF;
    IF EXISTS (SELECT 1 FROM public.brs_campagne c
                WHERE c.etablissement_id = NEW.etablissement_id AND c.id = NEW.campagne_id AND c.close_le IS NOT NULL) THEN
        RAISE EXCEPTION 'brs_bareme : le barème d''une campagne close ne change plus' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS brs_bareme_garde ON public.brs_bareme;
CREATE TRIGGER brs_bareme_garde BEFORE INSERT OR UPDATE OR DELETE ON public.brs_bareme
    FOR EACH ROW EXECUTE FUNCTION public.brs_bareme_garde();

ALTER TABLE public.brs_dossier ADD COLUMN IF NOT EXISTS cycle TEXT;
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'brs_dossier_cycle_ck' AND conrelid = 'public.brs_dossier'::regclass) THEN
        ALTER TABLE public.brs_dossier ADD CONSTRAINT brs_dossier_cycle_ck CHECK (
            cycle IS NULL OR (cycle IN ('college', 'lycee') AND (cycle = 'lycee' OR echelon IS NULL OR echelon <= 3))
        );
    END IF;
END
$$;

CREATE TABLE IF NOT EXISTS public.brs_relance (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    dossier_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    envoyee_par UUID NOT NULL,
    destinataires INTEGER NOT NULL CHECK (destinataires BETWEEN 0 AND 20),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT brs_relance_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT brs_relance_dossier_fk FOREIGN KEY (etablissement_id, dossier_id)
        REFERENCES public.brs_dossier (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS brs_relance_dossier_idx ON public.brs_relance (etablissement_id, dossier_id, cree_le DESC);

DROP TRIGGER IF EXISTS brs_relance_garde ON public.brs_relance;
CREATE TRIGGER brs_relance_garde BEFORE UPDATE OR DELETE ON public.brs_relance
    FOR EACH ROW EXECUTE FUNCTION public.brs_ajout_seul();

SELECT ent_rls_poser(ARRAY['brs_bareme', 'brs_relance']);
