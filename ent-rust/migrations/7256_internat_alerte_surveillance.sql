-- 7256 — Socle 41 (internat), INT-214 : alerte « bâtiment sans surveillant » à l'heure d'ouverture (CIT-41).
-- Une alerte par bâtiment, nuit et motif (la clé unique rend la tâche rejouable). Aucune donnée de personne.
-- Additive et rejouable (E8).

CREATE TABLE IF NOT EXISTS public.ent_internat_alerte_surveillance (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    batiment_id UUID NOT NULL,
    nuit DATE NOT NULL,
    motif TEXT NOT NULL CHECK (motif IN ('personne_planifiee', 'service_non_pris')),
    emis_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_internat_alerte_surveillance_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_internat_alerte_surveillance_uq UNIQUE (etablissement_id, batiment_id, nuit, motif),
    CONSTRAINT ent_internat_alerte_surveillance_batiment_fk FOREIGN KEY (etablissement_id, batiment_id)
        REFERENCES public.ent_batiment (etablissement_id, id)
);

SELECT public.ent_rls_poser(ARRAY['ent_internat_alerte_surveillance']);
