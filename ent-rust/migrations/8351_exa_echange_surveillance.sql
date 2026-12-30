-- 8351 — Socle 38, EXA-152 : une personne propose sa surveillance à ses collègues, qui peuvent la reprendre.
-- La demande disparaît avec la surveillance (retrait ou reprise). Additive et rejouable ; RLS.
CREATE TABLE IF NOT EXISTS public.ent_exa_echange (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    surveillance_id UUID NOT NULL,
    demandeur UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_echange_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_echange_surv_uq UNIQUE (etablissement_id, surveillance_id),
    CONSTRAINT ent_exa_echange_surv_fk FOREIGN KEY (etablissement_id, surveillance_id)
        REFERENCES public.ent_exa_surveillance (etablissement_id, id) ON DELETE CASCADE
);
SELECT public.ent_rls_poser(ARRAY['ent_exa_echange']);
