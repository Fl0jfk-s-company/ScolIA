-- Socle 50 (premier degré), E50-1, cas limite 10 — jours de classe datés : une école qui passe de quatre à quatre
-- jours et demi en cours d'année pose un rythme « à partir du » ; avant cette date, les jours du profil valent.
-- Additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_ecole_rythme (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    site_id UUID NOT NULL,
    a_partir_du DATE NOT NULL,
    ouvert_lun BOOLEAN NOT NULL,
    ouvert_mar BOOLEAN NOT NULL,
    ouvert_mer BOOLEAN NOT NULL,
    ouvert_jeu BOOLEAN NOT NULL,
    ouvert_ven BOOLEAN NOT NULL,
    ouvert_sam BOOLEAN NOT NULL,
    ouvert_dim BOOLEAN NOT NULL,
    pose_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ecole_rythme_uq UNIQUE (etablissement_id, site_id, a_partir_du),
    CONSTRAINT ent_ecole_rythme_un_jour_chk CHECK (
        ouvert_lun OR ouvert_mar OR ouvert_mer OR ouvert_jeu OR ouvert_ven OR ouvert_sam OR ouvert_dim)
);
SELECT public.ent_rls_poser(ARRAY['ent_ecole_rythme']);
