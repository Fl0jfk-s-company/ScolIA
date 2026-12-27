-- 7306 — Socle 43, PS4 : un seul titulaire de l'autorité parentale autorise l'adhésion (défaut), ou les deux (réglage
-- d'établissement). Chaque accord est gardé par personne. Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_as_reglage (
    etablissement_id UUID PRIMARY KEY CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    deux_titulaires BOOLEAN NOT NULL DEFAULT false,
    maj_par UUID NOT NULL,
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS public.ent_as_autorisation (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    adhesion_id UUID NOT NULL,
    personne_id UUID NOT NULL,
    autorisee_le DATE NOT NULL,
    autorisee_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_as_autorisation_pk PRIMARY KEY (etablissement_id, adhesion_id, personne_id),
    CONSTRAINT ent_as_autorisation_adhesion_fk FOREIGN KEY (etablissement_id, adhesion_id)
        REFERENCES public.ent_as_adhesion (etablissement_id, id)
);

SELECT public.ent_rls_poser(ARRAY['ent_as_reglage', 'ent_as_autorisation']);
