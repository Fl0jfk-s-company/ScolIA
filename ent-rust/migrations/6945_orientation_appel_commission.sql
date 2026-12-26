-- 6945 — Socle 23, lot B9 (suite) : composition de la commission d'appel (R-B08) et maintien dans la classe d'origine
-- demandé par la famille après un appel non retenu (D. 331-37). Additive et rejouable ; relations qualifiées `public.`.
CREATE TABLE IF NOT EXISTS public.orn_commission_membre (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    appel_id UUID NOT NULL,
    nom TEXT NOT NULL CHECK (length(btrim(nom)) BETWEEN 2 AND 160),
    qualite TEXT NOT NULL CHECK (length(btrim(qualite)) BETWEEN 2 AND 160),
    saisi_par UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT orn_commission_membre_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT orn_commission_membre_appel_fk FOREIGN KEY (etablissement_id, appel_id)
        REFERENCES public.orn_appel (etablissement_id, id) ON DELETE RESTRICT
);
SELECT ent_rls_poser(ARRAY['orn_commission_membre']);

ALTER TABLE public.orn_appel ADD COLUMN IF NOT EXISTS maintien_demande_le TIMESTAMPTZ;
ALTER TABLE public.orn_appel ADD COLUMN IF NOT EXISTS maintien_demande_par UUID REFERENCES public.ent_user (id);
ALTER TABLE public.orn_appel ADD COLUMN IF NOT EXISTS maintien_accorde_le TIMESTAMPTZ;
ALTER TABLE public.orn_appel ADD COLUMN IF NOT EXISTS maintien_accorde_par UUID REFERENCES public.ent_user (id);
