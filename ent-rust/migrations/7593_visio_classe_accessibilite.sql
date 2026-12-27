-- 7593 — Socle 33, lot VI10 (côté données) : préférences d'affichage d'une personne et épinglage de l'interprète.
CREATE TABLE IF NOT EXISTS public.ent_visio_preference (
    etablissement_id      UUID NOT NULL,
    personne_id           UUID NOT NULL,
    audio_seul            BOOLEAN NOT NULL DEFAULT false,
    camera_coupee         BOOLEAN NOT NULL DEFAULT false,
    flou_arriere_plan     BOOLEAN NOT NULL DEFAULT false,
    agrandir_partage      BOOLEAN NOT NULL DEFAULT false,
    epingler_interprete   BOOLEAN NOT NULL DEFAULT true,
    raccourcis_clavier    BOOLEAN NOT NULL DEFAULT true,
    updated_at            TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, personne_id)
);
SELECT ent_rls_poser(ARRAY['ent_visio_preference']);
