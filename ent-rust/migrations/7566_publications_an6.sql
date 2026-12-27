-- Socle 17, lot AN6 : résumé hebdomadaire (un par personne et par semaine) et refus de ce résumé par la personne.
CREATE TABLE IF NOT EXISTS public.ent_pub_resume (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    user_id          UUID NOT NULL REFERENCES public.ent_user (id) ON DELETE RESTRICT,
    semaine          DATE NOT NULL,
    nb_non_lues      INTEGER NOT NULL CHECK (nb_non_lues > 0),
    cree_le          TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_pub_resume_uq UNIQUE (etablissement_id, user_id, semaine)
);

CREATE TABLE IF NOT EXISTS public.ent_pub_resume_preference (
    etablissement_id UUID NOT NULL,
    user_id          UUID NOT NULL REFERENCES public.ent_user (id) ON DELETE RESTRICT,
    desactive        BOOLEAN NOT NULL DEFAULT false,
    modifie_le       TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, user_id)
);

SELECT ent_rls_poser(ARRAY['ent_pub_resume', 'ent_pub_resume_preference']);
