-- 8650 — Socle 37, lot OR1 : mode « doublon » d'une année (ORI-399, R-OR32, D-034). Pendant que la campagne est tenue en
-- parallèle de Charlemagne, aucun avis ne part aux familles ni aux élèves tant que la direction ne l'a pas décidé
-- explicitement (`avis_familles`). Sans ligne : année « réelle ». Additive et rejouable ; RLS.
CREATE TABLE IF NOT EXISTS public.ent_ori_campagne_mode (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    mode TEXT NOT NULL CHECK (mode IN ('reel', 'doublon')),
    avis_familles BOOLEAN NOT NULL DEFAULT false,
    decide_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    decide_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, annee_id),
    CONSTRAINT ent_ori_campagne_mode_annee_fk FOREIGN KEY (etablissement_id, annee_id)
        REFERENCES public.ent_annee_scolaire (etablissement_id, id) ON DELETE RESTRICT
);
SELECT public.ent_rls_poser(ARRAY['ent_ori_campagne_mode']);
