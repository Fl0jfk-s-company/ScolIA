-- Socle 46, DEM2 (IVD-259) : qui a ouvert une liste électorale. Conservé douze mois.
CREATE TABLE IF NOT EXISTS public.ent_election_liste_acces (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    election_id UUID NOT NULL,
    user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_election_liste_acces_fk FOREIGN KEY (etablissement_id, election_id)
        REFERENCES public.ent_election (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_election_liste_acces_idx ON public.ent_election_liste_acces (etablissement_id, election_id, cree_le DESC);
SELECT ent_rls_poser(ARRAY['ent_election_liste_acces']);
