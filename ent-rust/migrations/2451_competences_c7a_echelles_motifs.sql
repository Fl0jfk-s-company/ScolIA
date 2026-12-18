-- 2451 — Socle 22, lot C7a : échelles propres à un élément (CECRL, LSL, acquis) et motif interne d'un « non évaluable »
-- (`22_COMPETENCES.md` §12.1, §12.3 ; CC-17 ; R-C5). Additive et rejouable ; RLS posée ; aucune colonne JSON.
--
-- 1. Une langue vivante se positionne sur l'échelle du CECRL, une compétence du lycée sur l'échelle du LSL, un référentiel
--    de diplôme souvent sur « acquis / non acquis » : l'échelle d'un élément peut donc différer de celle de l'année du
--    niveau de l'élève. Sans ligne ici, l'élément suit l'échelle de l'année (comportement de C2).
-- 2. Un positionnement « non évaluable » (élève allophone, CC-17) porte un MOTIF INTERNE codé, jamais montré à la famille
--    ni à l'élève ; un autre statut n'en porte pas. La contrainte n'est pas validée sur les lignes déjà présentes (aucune
--    en production : la source « observation » vient d'être ouverte), seulement sur les nouvelles.

CREATE TABLE IF NOT EXISTS public.cmp_element_echelle (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    element_id UUID NOT NULL,
    echelle_code TEXT NOT NULL CHECK (echelle_code IN ('cecrl', 'lsl', 'acquis')),
    defini_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, element_id),
    CONSTRAINT cmp_element_echelle_element_fk FOREIGN KEY (etablissement_id, element_id)
        REFERENCES public.cmp_element (etablissement_id, id) ON DELETE CASCADE
);

ALTER TABLE public.cmp_positionnement ADD COLUMN IF NOT EXISTS motif_non_evaluable_code TEXT;
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'cmp_positionnement_motif_ne_chk') THEN
        ALTER TABLE public.cmp_positionnement ADD CONSTRAINT cmp_positionnement_motif_ne_chk CHECK (
            (statut = 'non_evaluable') = (motif_non_evaluable_code IS NOT NULL)
            AND (motif_non_evaluable_code IS NULL OR motif_non_evaluable_code IN ('allophone_premiere_annee', 'adaptation_dispositif', 'autre'))
        ) NOT VALID;
    END IF;
END $$;

SELECT ent_rls_poser(ARRAY['cmp_element_echelle']);
