-- DEM6 (IVD-208, IVD-209) : ce qui s'applique (grille tarifaire, budget) face à sa délibération.
-- Une délibération votée hors de l'ordre du jour de l'objet se rattache après coup (son contenu ne change pas),
-- ou l'établissement déclare la référence d'une décision prise hors de l'ENT.
CREATE TABLE IF NOT EXISTS public.ent_acte_rattachement (
    etablissement_id  UUID NOT NULL,
    objet_type        TEXT NOT NULL CHECK (objet_type IN ('tarif', 'budget', 'dbm')),
    objet_id          UUID NOT NULL,
    deliberation_id   UUID,
    reference_externe TEXT CHECK (reference_externe IS NULL OR char_length(btrim(reference_externe)) BETWEEN 1 AND 200),
    par               UUID NOT NULL,
    le                TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, objet_type, objet_id),
    CONSTRAINT ent_acte_rattachement_un_chk CHECK ((deliberation_id IS NULL) <> (reference_externe IS NULL)),
    CONSTRAINT ent_acte_rattachement_delib_fk FOREIGN KEY (etablissement_id, deliberation_id)
        REFERENCES public.ent_deliberation (etablissement_id, id) ON DELETE RESTRICT
);

-- Réglage : chaque établissement choisit les types d'actes dont il veut être alerté.
ALTER TABLE public.ent_acte_delai ADD COLUMN IF NOT EXISTS surveiller BOOLEAN NOT NULL DEFAULT true;

SELECT ent_rls_poser(ARRAY['ent_acte_rattachement']);
