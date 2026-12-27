-- 7311 — Socle 43, PS9 : convention avec le partenaire d'une offre et accès de suivi du partenaire.
-- L'accès ne montre que des nombres (jamais un nom d'élève ni de famille). Seule l'empreinte du code est gardée.
-- Additive et rejouable ; RLS par `ent_rls_poser`.

CREATE TABLE IF NOT EXISTS public.ent_part_convention (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    offre_id UUID NOT NULL,
    reference TEXT NOT NULL DEFAULT '' CHECK (length(reference) <= 80),
    signataire TEXT NOT NULL DEFAULT '' CHECK (length(signataire) <= 120),
    du DATE NOT NULL,
    au DATE NOT NULL,
    signee_le DATE,
    assurance_au DATE,
    close_le TIMESTAMPTZ,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_part_convention_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_part_convention_dates_chk CHECK (au >= du),
    CONSTRAINT ent_part_convention_offre_fk FOREIGN KEY (etablissement_id, offre_id)
        REFERENCES public.ent_part_offre (etablissement_id, id) ON DELETE CASCADE
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_part_convention_courante_uq
    ON public.ent_part_convention (etablissement_id, offre_id) WHERE close_le IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_part_acces (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    offre_id UUID NOT NULL,
    empreinte TEXT NOT NULL CHECK (empreinte ~ '^[0-9a-f]{64}$'),
    expire_le DATE NOT NULL,
    revoque_le TIMESTAMPTZ,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_part_acces_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_part_acces_empreinte_uq UNIQUE (etablissement_id, empreinte),
    CONSTRAINT ent_part_acces_offre_fk FOREIGN KEY (etablissement_id, offre_id)
        REFERENCES public.ent_part_offre (etablissement_id, id) ON DELETE CASCADE
);

SELECT public.ent_rls_poser(ARRAY['ent_part_convention', 'ent_part_acces']);
