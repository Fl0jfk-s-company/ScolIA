-- Socle 47, lot PI10 (CPI-14) : les chiffres de l'année précédente repris de l'ancien logiciel, marqués « source externe ». Ce sont des
-- AGRÉGATS : aucun nom. Ils ne servent que de comparaison quand ScolIA n'a pas calculé la période équivalente. Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.pil_valeur_externe (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    indicateur_code TEXT NOT NULL CHECK (char_length(indicateur_code) BETWEEN 1 AND 80),
    periode_id UUID NOT NULL,
    cellule TEXT NOT NULL CHECK (char_length(cellule) BETWEEN 1 AND 120),
    valeur DOUBLE PRECISION NOT NULL,
    source TEXT NOT NULL CHECK (source IN ('charlemagne', 'siecle_bee', 'autre')),
    importe_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    importe_par_user_id UUID NOT NULL,
    CONSTRAINT pil_valeur_externe_periode_fk FOREIGN KEY (etablissement_id, periode_id) REFERENCES public.pil_periode (etablissement_id, id)
);
CREATE UNIQUE INDEX IF NOT EXISTS pil_valeur_externe_cellule_uq ON public.pil_valeur_externe (etablissement_id, indicateur_code, periode_id, lower(cellule));

SELECT ent_rls_poser(ARRAY['pil_valeur_externe']);
