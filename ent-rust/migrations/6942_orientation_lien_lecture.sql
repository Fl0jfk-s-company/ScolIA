-- 6942 — Socle 23 : consultation d'une fiche de dialogue par un responsable **sans compte**, par lien personnel,
-- en lecture seule (R-B27). Le jeton du lien et le code sont dérivés (HMAC) sous le secret serveur : rien n'est stocké.
-- Additive et rejouable.

ALTER TABLE public.orn_campagne ADD COLUMN IF NOT EXISTS lien_sans_compte BOOLEAN NOT NULL DEFAULT true;

CREATE TABLE IF NOT EXISTS public.orn_lien (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fiche_id UUID NOT NULL,
    -- Le lien de responsabilité (personne ↔ élève) pour lequel le lien personnel est émis.
    lien_id UUID NOT NULL,
    personne_id UUID NOT NULL,
    etape TEXT NOT NULL,
    expire_le TIMESTAMPTZ NOT NULL,
    annule_le TIMESTAMPTZ,
    code_compteur SMALLINT NOT NULL DEFAULT 0,
    code_expire_le TIMESTAMPTZ,
    code_essais SMALLINT NOT NULL DEFAULT 0,
    envoye_le TIMESTAMPTZ,
    -- L'utilisateur dont le geste a fait partir le lien.
    cree_par UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT orn_lien_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT orn_lien_fiche_fk FOREIGN KEY (etablissement_id, fiche_id)
        REFERENCES public.orn_fiche (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT orn_lien_personne_fk FOREIGN KEY (etablissement_id, personne_id)
        REFERENCES public.ent_personne (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT orn_lien_etape_chk CHECK (etape IN ('demande_provisoire', 'demande_definitive', 'decision')),
    CONSTRAINT orn_lien_code_chk CHECK (code_compteur BETWEEN 0 AND 10 AND code_essais BETWEEN 0 AND 5)
);
CREATE UNIQUE INDEX IF NOT EXISTS orn_lien_courant_uq ON public.orn_lien (etablissement_id, fiche_id, lien_id, etape)
    WHERE annule_le IS NULL;

SELECT ent_rls_poser(ARRAY['orn_lien']);
