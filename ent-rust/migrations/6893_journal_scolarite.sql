-- Traces des décisions sur la découverte des spécialités et la répartition : qui a fait quoi, sur quel élève.
CREATE TABLE IF NOT EXISTS ent_rep_journal (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    module TEXT NOT NULL CHECK (module IN ('specialites', 'repartition')),
    campagne_id UUID NOT NULL,
    eleve_id UUID REFERENCES ent_eleve (id) ON DELETE CASCADE,
    action TEXT NOT NULL CHECK (char_length(action) BETWEEN 1 AND 40),
    detail TEXT NOT NULL DEFAULT '' CHECK (char_length(detail) <= 200),
    par UUID NOT NULL,
    le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS ent_rep_journal_campagne_idx ON ent_rep_journal (etablissement_id, campagne_id, le);

SELECT ent_rls_poser(ARRAY['ent_rep_journal']);
