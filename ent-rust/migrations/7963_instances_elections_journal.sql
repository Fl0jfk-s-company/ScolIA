-- Socle 46, DEM3 : journal d'un scrutin (incidents au procès-verbal, report de date, rappels aux électeurs).
CREATE TABLE IF NOT EXISTS public.ent_election_journal (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    election_id      UUID NOT NULL,
    nature           TEXT NOT NULL CHECK (nature IN ('incident', 'report', 'rappel')),
    texte            TEXT NOT NULL CHECK (char_length(btrim(texte)) BETWEEN 1 AND 2000),
    saisi_par        UUID NOT NULL,
    saisi_le         TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_election_journal_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_election_journal_election_fk FOREIGN KEY (etablissement_id, election_id)
        REFERENCES public.ent_election (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_election_journal_idx ON public.ent_election_journal (etablissement_id, election_id, saisi_le);

SELECT ent_rls_poser(ARRAY['ent_election_journal']);
