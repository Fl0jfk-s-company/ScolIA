-- Socle 46, DEM7 (IVD-218) : les dates d'une élection ne s'inscrivent qu'une fois à l'agenda. Table à part : une élection
-- proclamée ne se modifie plus.
CREATE TABLE IF NOT EXISTS public.ent_election_agenda (
    election_id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    inscrit_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_election_agenda_fk FOREIGN KEY (etablissement_id, election_id)
        REFERENCES public.ent_election (etablissement_id, id) ON DELETE CASCADE
);
SELECT ent_rls_poser(ARRAY['ent_election_agenda']);
