-- Socle 14, AS7 (suite) : un fait de la main courante peut désigner des élèves. Lu par la direction et le CPE sur la
-- fiche de l'élève, jamais par la famille.

CREATE TABLE IF NOT EXISTS ent_accueil_mc_eleve (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    entree_id        UUID NOT NULL,
    eleve_id         UUID NOT NULL REFERENCES ent_eleve (id),
    par              UUID NOT NULL REFERENCES ent_user (id),
    le               TIMESTAMPTZ NOT NULL,
    UNIQUE (etablissement_id, entree_id, eleve_id),
    FOREIGN KEY (etablissement_id, entree_id) REFERENCES public.ent_accueil_mc_entree (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_accueil_mc_eleve_idx ON ent_accueil_mc_eleve (etablissement_id, eleve_id);

SELECT ent_rls_poser(ARRAY['ent_accueil_mc_eleve']);
