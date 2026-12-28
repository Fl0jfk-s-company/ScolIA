-- 7330 — Socle 39, lot ST3a : mise à l'abri (STG-330 à STG-332, R-SG28, `39_STAGES.md` §32). Tant qu'une ligne est
-- ouverte (`levee_le` NULL), rien n'arrive à l'organisme pour ce stage et aucun de ses liens ne s'ouvre. La table ne
-- porte aucun contenu du signalement. `declenchee_par` NULL : déclenchée à la réception du signalement.
-- Additive, rejouable, RLS posée.

CREATE TABLE IF NOT EXISTS public.ent_stage_mise_a_l_abri (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    stage_id UUID NOT NULL,
    signalement_id UUID,
    declenchee_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    declenchee_par UUID,
    prevenu_le TIMESTAMPTZ,
    prevenu_par UUID,
    prevenu_canal TEXT CHECK (prevenu_canal IS NULL OR prevenu_canal IN ('courriel', 'autre')),
    levee_le TIMESTAMPTZ,
    levee_par UUID,
    levee_motif TEXT CHECK (levee_motif IS NULL OR char_length(levee_motif) <= 500),
    CONSTRAINT ent_stage_mise_a_l_abri_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_mise_a_l_abri_levee_chk CHECK ((levee_le IS NULL) = (levee_par IS NULL)),
    CONSTRAINT ent_stage_mise_a_l_abri_stage_fk FOREIGN KEY (etablissement_id, stage_id)
        REFERENCES public.ent_stage (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_stage_mise_a_l_abri_stage_idx
    ON public.ent_stage_mise_a_l_abri (etablissement_id, stage_id, declenchee_le DESC);
CREATE UNIQUE INDEX IF NOT EXISTS ent_stage_mise_a_l_abri_ouverte_uq
    ON public.ent_stage_mise_a_l_abri (etablissement_id, stage_id) WHERE levee_le IS NULL;

SELECT ent_rls_poser(ARRAY['ent_stage_mise_a_l_abri']);
