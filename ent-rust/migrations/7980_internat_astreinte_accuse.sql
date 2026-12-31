-- 7980 — Socle 41 (internat) : l'astreinte est réellement prévenue (R-IT43, INT-251) et les familles d'un interne absent
-- la nuit le sont aussi (INT-205, réglable). Additive et rejouable (E8). Aucune donnée de santé (R-IT6).

-- INT-205 : l'établissement choisit (par défaut : les familles sont prévenues d'une absence constatée la nuit).
ALTER TABLE public.ent_internat_parametres
    ADD COLUMN IF NOT EXISTS informer_familles_absence_nuit BOOLEAN NOT NULL DEFAULT true;

-- R-IT43 : une alerte va au niveau 1 de la chaîne d'astreinte ; sans accusé dans les 10 minutes, au niveau suivant.
CREATE TABLE IF NOT EXISTS public.ent_internat_astreinte_alerte (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    -- L'alerte d'origine (événement métier) : ni élève ni cause ici, le détail reste dans l'internat.
    source_id UUID NOT NULL,
    genre TEXT NOT NULL CHECK (genre IN ('alerte', 'cas')),
    nuit DATE NOT NULL,
    niveau SMALLINT NOT NULL CHECK (niveau BETWEEN 1 AND 3),
    user_id UUID NOT NULL REFERENCES public.ent_user (id),
    envoyee_le TIMESTAMPTZ NOT NULL,
    accusee_le TIMESTAMPTZ,
    accusee_par_user_id UUID REFERENCES public.ent_user (id),
    CONSTRAINT ent_internat_astreinte_alerte_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_internat_astreinte_alerte_uq UNIQUE (etablissement_id, source_id, niveau),
    CONSTRAINT ent_internat_astreinte_alerte_accuse_chk CHECK ((accusee_le IS NULL) = (accusee_par_user_id IS NULL))
);
CREATE INDEX IF NOT EXISTS ent_internat_astreinte_alerte_ouverte_idx
    ON public.ent_internat_astreinte_alerte (etablissement_id, source_id) WHERE accusee_le IS NULL;

-- INT-252 : une nuit ouverte sans chaîne d'astreinte complète est signalée une fois.
CREATE TABLE IF NOT EXISTS public.ent_internat_astreinte_manquante (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    nuit DATE NOT NULL,
    emis_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_internat_astreinte_manquante_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_internat_astreinte_manquante_uq UNIQUE (etablissement_id, nuit)
);

SELECT public.ent_rls_poser(ARRAY['ent_internat_astreinte_alerte', 'ent_internat_astreinte_manquante']);
