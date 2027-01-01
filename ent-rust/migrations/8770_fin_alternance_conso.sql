-- Socle 24, F6 (FAC-219, S-179, CF-76) : consommations datées imputées au parent qui a l'enfant ce jour-là (option par élève).
CREATE TABLE IF NOT EXISTS public.ent_fin_alternance_conso (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    actif BOOLEAN NOT NULL DEFAULT FALSE,
    maj_par UUID NOT NULL,
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, eleve_id),
    CONSTRAINT ent_fin_alternance_conso_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE CASCADE
);
SELECT ent_rls_poser(ARRAY['ent_fin_alternance_conso']);
