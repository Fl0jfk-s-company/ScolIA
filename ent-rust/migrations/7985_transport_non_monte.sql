-- 7985 — Socle 43, PS5 : élève signalé non monté dans son car (PSC-212). Fait daté, jamais supprimé ; additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_transport_non_monte (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    abonnement_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    jour DATE NOT NULL,
    sens TEXT NOT NULL CHECK (sens IN ('matin', 'soir')),
    signale_par UUID NOT NULL,
    signale_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_transport_non_monte_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_transport_non_monte_jour_uq UNIQUE (etablissement_id, eleve_id, jour, sens),
    CONSTRAINT ent_transport_non_monte_abo_fk FOREIGN KEY (etablissement_id, abonnement_id)
        REFERENCES public.ent_transport_abonnement (etablissement_id, id),
    CONSTRAINT ent_transport_non_monte_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id)
);
SELECT ent_rls_poser(ARRAY['ent_transport_non_monte']);
