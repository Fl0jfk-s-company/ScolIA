-- Socle 31, lots AU8 et AU12 : contrôles de cohérence (chacun éteint tant que l'établissement ne l'a pas coché) et
-- vigilance précoce (éteinte par défaut, activée seulement après confirmation de l'analyse d'impact et de l'information
-- des familles). La liste de vigilance n'est pas stockée : seule la mention « vu » l'est.

CREATE TABLE IF NOT EXISTS public.ent_controle_reglage (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    controle_code TEXT NOT NULL,
    actif BOOLEAN NOT NULL DEFAULT false,
    regle_par UUID NOT NULL,
    regle_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_controle_reglage_uq UNIQUE (etablissement_id, controle_code)
);

CREATE TABLE IF NOT EXISTS public.ent_controle_anomalie (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    controle_code TEXT NOT NULL,
    objet_id UUID NOT NULL,
    ouverte_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    prise_par UUID,
    ignoree_motif TEXT CHECK (ignoree_motif IS NULL OR ignoree_motif IN ('normal_ici', 'en_cours', 'autre')),
    reexamen_le DATE,
    close_le TIMESTAMPTZ
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_controle_anomalie_ouverte_uq
    ON public.ent_controle_anomalie (etablissement_id, controle_code, objet_id) WHERE close_le IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_vigilance_reglage (
    etablissement_id UUID PRIMARY KEY CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    actif BOOLEAN NOT NULL DEFAULT false,
    seuil_retards INTEGER NOT NULL DEFAULT 4 CHECK (seuil_retards BETWEEN 1 AND 100),
    seuil_absences INTEGER NOT NULL DEFAULT 3 CHECK (seuil_absences BETWEEN 1 AND 100),
    regle_par UUID NOT NULL,
    regle_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS public.ent_vigilance_vu (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    vu_par UUID NOT NULL,
    jusqu_au DATE NOT NULL,
    vu_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_vigilance_vu_uq UNIQUE (etablissement_id, eleve_id)
);

SELECT public.ent_rls_poser(ARRAY['ent_controle_reglage', 'ent_controle_anomalie', 'ent_vigilance_reglage', 'ent_vigilance_vu']);
