-- 7981 — Socle 43 (périscolaire) : départ marqué (seul, car, internat) et élèves non récupérés après la fin (R-PS18, PSC-151,
-- PSC-155, PSC-259). Additive et rejouable (E8).

CREATE TABLE IF NOT EXISTS public.ent_per_depart (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    seance_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    mode TEXT NOT NULL CHECK (mode IN ('seul', 'car', 'internat')),
    marque_par UUID NOT NULL REFERENCES public.ent_user (id),
    marque_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_per_depart_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_per_depart_eleve_uq UNIQUE (etablissement_id, seance_id, eleve_id),
    CONSTRAINT ent_per_depart_seance_fk FOREIGN KEY (etablissement_id, seance_id)
        REFERENCES public.ent_per_seance (etablissement_id, id),
    CONSTRAINT ent_per_depart_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id)
);

-- Réglage : minutes après la fin au-delà desquelles un élève ni remis ni parti est signalé.
CREATE TABLE IF NOT EXISTS public.ent_per_reglage_garde (
    etablissement_id UUID PRIMARY KEY
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    delai_non_recuperes_min SMALLINT NOT NULL DEFAULT 15 CHECK (delai_non_recuperes_min BETWEEN 0 AND 120),
    modifie_par UUID REFERENCES public.ent_user (id),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Une alerte par séance (la tâche est rejouable).
CREATE TABLE IF NOT EXISTS public.ent_per_non_recupere (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    seance_id UUID NOT NULL,
    nb SMALLINT NOT NULL,
    emis_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_per_non_recupere_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_per_non_recupere_seance_uq UNIQUE (etablissement_id, seance_id),
    CONSTRAINT ent_per_non_recupere_seance_fk FOREIGN KEY (etablissement_id, seance_id)
        REFERENCES public.ent_per_seance (etablissement_id, id)
);

SELECT public.ent_rls_poser(ARRAY['ent_per_depart', 'ent_per_reglage_garde', 'ent_per_non_recupere']);
