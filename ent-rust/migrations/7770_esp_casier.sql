-- Socle 32, lot ET7 (`32_BUREAUTIQUE.md` §13) : casier et distributions. Un personnel remet un document, à l'identique, aux
-- élèves d'un espace qu'il anime ; la famille ne le voit que si l'auteur l'a coché. La version remise est figée dans la
-- remise : modifier le document source ne change pas ce que l'élève a reçu. Additif, rejouable.

CREATE TABLE IF NOT EXISTS public.ent_casier_distribution (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    auteur_personne_id UUID NOT NULL,
    espace_id UUID NOT NULL,
    element_id UUID NOT NULL,
    version_id UUID NOT NULL,
    nom TEXT NOT NULL,
    consigne TEXT CHECK (consigne IS NULL OR char_length(consigne) <= 500),
    a_montrer_famille BOOLEAN NOT NULL DEFAULT false,
    disponible_le DATE NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_casier_distribution_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_casier_distribution_auteur_fk FOREIGN KEY (etablissement_id, auteur_personne_id)
        REFERENCES ent_personne (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_casier_distribution_auteur_idx
    ON public.ent_casier_distribution (etablissement_id, auteur_personne_id, cree_le DESC);
CREATE INDEX IF NOT EXISTS ent_casier_distribution_element_idx
    ON public.ent_casier_distribution (etablissement_id, element_id);

CREATE TABLE IF NOT EXISTS public.ent_casier_remise (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    distribution_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    ouvert_le TIMESTAMPTZ,
    retire_le TIMESTAMPTZ,
    relance_le TIMESTAMPTZ,
    CONSTRAINT ent_casier_remise_uq UNIQUE (etablissement_id, distribution_id, eleve_id),
    CONSTRAINT ent_casier_remise_distribution_fk FOREIGN KEY (etablissement_id, distribution_id)
        REFERENCES ent_casier_distribution (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_casier_remise_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_casier_remise_eleve_idx ON public.ent_casier_remise (etablissement_id, eleve_id);

SELECT public.ent_rls_poser(ARRAY['ent_casier_distribution', 'ent_casier_remise']);
