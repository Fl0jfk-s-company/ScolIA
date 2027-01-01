-- Socle 39, ST5 (STG-283) : note certificative **proposée** au professeur à partir du stage. Rien n'entre dans les notes :
-- le professeur habilité la saisit lui-même.
CREATE TABLE IF NOT EXISTS public.ent_stage_note_proposee (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    stage_id UUID NOT NULL,
    note NUMERIC(4,2) NOT NULL CHECK (note BETWEEN 0 AND 20),
    proposee_par UUID NOT NULL,
    proposee_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, stage_id)
);
SELECT ent_rls_poser(ARRAY['ent_stage_note_proposee']);
