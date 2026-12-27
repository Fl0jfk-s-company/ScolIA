-- Socle 31, lots AU4 et AU5 : pilotage des règles de l'établissement. Gel général (les règles ne produisent plus rien
-- jusqu'à la date dite) et exclusion d'un élève d'une règle (correction à la main d'un cas particulier).

CREATE TABLE IF NOT EXISTS public.ent_auto_gel (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    motif TEXT NOT NULL CHECK (motif IN ('deuil', 'evenement_grave', 'greve', 'fermeture', 'autre')),
    jusqu_au DATE NOT NULL,
    pose_par UUID NOT NULL,
    pose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    leve_le TIMESTAMPTZ,
    leve_par UUID,
    CONSTRAINT ent_auto_gel_uq UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_auto_regle_exclusion (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    regle_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    jusqu_au DATE,
    ajoute_par UUID NOT NULL,
    ajoute_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_auto_regle_exclusion_uq UNIQUE (etablissement_id, regle_id, eleve_id),
    CONSTRAINT ent_auto_regle_exclusion_regle_fk FOREIGN KEY (etablissement_id, regle_id)
        REFERENCES public.ent_auto_regle (etablissement_id, id)
);

SELECT public.ent_rls_poser(ARRAY['ent_auto_gel', 'ent_auto_regle_exclusion']);
