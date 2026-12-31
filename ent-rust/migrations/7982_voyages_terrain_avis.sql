-- 7982 — Socle 42 (voyages), VOY-186 / VOY-188 : l'avis aux familles décidé par la direction pendant la sortie (retard,
-- incident de transport). L'événement de terrain reste immuable ; l'envoi est un fait à part, une fois par événement.
CREATE TABLE IF NOT EXISTS public.ent_sortie_terrain_avis (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    terrain_id UUID NOT NULL,
    envoye_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    envoye_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    nb_destinataires INTEGER NOT NULL,
    CONSTRAINT ent_sortie_terrain_avis_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_sortie_terrain_avis_uq UNIQUE (etablissement_id, terrain_id)
);
SELECT public.ent_rls_poser(ARRAY['ent_sortie_terrain_avis']);
