-- 7291 — Socle 43, PS1, PS7 et PS8 : entités organisatrices, critères d'accès, payeur, accord des titulaires (moteur
-- d'accords du socle 18), attribution des places par priorités et tirage au sort rejouable, reconduction à la rentrée.
-- Additive et rejouable ; RLS par `ent_rls_poser` ; aucun JSON.

CREATE TABLE IF NOT EXISTS public.ent_per_organisateur (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    code TEXT NOT NULL CHECK (code ~ '^[a-z0-9_]{1,40}$'),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 100),
    nature TEXT NOT NULL CHECK (nature IN ('etablissement', 'association', 'ogec', 'collectivite', 'prestataire')),
    actif BOOLEAN NOT NULL DEFAULT true,
    cree_par UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_per_organisateur_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_per_organisateur_code_uq UNIQUE (etablissement_id, code)
);

ALTER TABLE public.ent_per_activite ADD COLUMN IF NOT EXISTS organisateur_id UUID;
-- Qui paie : la famille (ligne à facturer), l'établissement (pris en charge) ou l'organisateur encaisse lui-même.
ALTER TABLE public.ent_per_activite ADD COLUMN IF NOT EXISTS payeur TEXT NOT NULL DEFAULT 'famille';
ALTER TABLE public.ent_per_activite ADD COLUMN IF NOT EXISTS accord_objet_code TEXT;
ALTER TABLE public.ent_per_activite ADD COLUMN IF NOT EXISTS accord_usage_code TEXT;
-- NULL = réglage de l'établissement.
ALTER TABLE public.ent_per_activite ADD COLUMN IF NOT EXISTS attribution TEXT;
ALTER TABLE public.ent_per_activite ADD COLUMN IF NOT EXISTS attribuee_le TIMESTAMPTZ;
ALTER TABLE public.ent_per_activite ADD COLUMN IF NOT EXISTS reconduite_de UUID;

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_per_activite_payeur_chk') THEN
        ALTER TABLE public.ent_per_activite ADD CONSTRAINT ent_per_activite_payeur_chk
            CHECK (payeur IN ('famille', 'etablissement', 'organisateur'));
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_per_activite_accord_chk') THEN
        ALTER TABLE public.ent_per_activite ADD CONSTRAINT ent_per_activite_accord_chk
            CHECK ((accord_objet_code IS NULL) = (accord_usage_code IS NULL));
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_per_activite_attribution_chk') THEN
        ALTER TABLE public.ent_per_activite ADD CONSTRAINT ent_per_activite_attribution_chk
            CHECK (attribution IS NULL OR attribution IN ('arrivee', 'tirage'));
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_per_activite_organisateur_fk') THEN
        ALTER TABLE public.ent_per_activite ADD CONSTRAINT ent_per_activite_organisateur_fk
            FOREIGN KEY (etablissement_id, organisateur_id) REFERENCES public.ent_per_organisateur (etablissement_id, id);
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_per_activite_reconduite_fk') THEN
        ALTER TABLE public.ent_per_activite ADD CONSTRAINT ent_per_activite_reconduite_fk
            FOREIGN KEY (etablissement_id, reconduite_de) REFERENCES public.ent_per_activite (etablissement_id, id);
    END IF;
END
$$;

-- Critères d'accès (configuration, remplaçable) : OU au sein d'une nature, ET entre natures.
CREATE TABLE IF NOT EXISTS public.ent_per_critere (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    activite_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('niveau', 'classe', 'groupe', 'regime', 'age_min', 'age_max')),
    reference_id UUID,
    valeur TEXT,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_per_critere_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_per_critere_activite_fk FOREIGN KEY (etablissement_id, activite_id)
        REFERENCES public.ent_per_activite (etablissement_id, id),
    CONSTRAINT ent_per_critere_forme_chk CHECK (
        (nature IN ('niveau', 'classe', 'groupe') AND reference_id IS NOT NULL AND valeur IS NULL)
        OR (nature IN ('regime', 'age_min', 'age_max') AND reference_id IS NULL AND valeur IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS ent_per_critere_activite_idx ON public.ent_per_critere (etablissement_id, activite_id);

CREATE TABLE IF NOT EXISTS public.ent_per_reglage (
    etablissement_id UUID PRIMARY KEY CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    attribution TEXT NOT NULL DEFAULT 'arrivee' CHECK (attribution IN ('arrivee', 'tirage')),
    -- Priorités dans l'ordre (la première pèse le plus).
    priorites TEXT[] NOT NULL DEFAULT '{}' CHECK (priorites <@ ARRAY['reconduit', 'sans_autre_activite']::TEXT[]),
    modifie_par UUID NOT NULL,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Trace d'un tirage : graine et ordre obtenu, pour le rejouer à l'identique.
CREATE TABLE IF NOT EXISTS public.ent_per_tirage (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    activite_id UUID NOT NULL,
    graine BIGINT NOT NULL,
    priorites TEXT[] NOT NULL,
    places SMALLINT,
    candidats INTEGER NOT NULL,
    fait_par UUID NOT NULL,
    fait_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_per_tirage_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_per_tirage_activite_uq UNIQUE (etablissement_id, activite_id),
    CONSTRAINT ent_per_tirage_activite_fk FOREIGN KEY (etablissement_id, activite_id)
        REFERENCES public.ent_per_activite (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_per_tirage_rang (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    tirage_id UUID NOT NULL,
    inscription_id UUID NOT NULL,
    rang INTEGER NOT NULL,
    groupe_priorite SMALLINT NOT NULL,
    retenu BOOLEAN NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_per_tirage_rang_uq UNIQUE (etablissement_id, tirage_id, inscription_id),
    CONSTRAINT ent_per_tirage_rang_tirage_fk FOREIGN KEY (etablissement_id, tirage_id)
        REFERENCES public.ent_per_tirage (etablissement_id, id),
    CONSTRAINT ent_per_tirage_rang_inscription_fk FOREIGN KEY (etablissement_id, inscription_id)
        REFERENCES public.ent_per_inscription (etablissement_id, id)
);

CREATE OR REPLACE FUNCTION public.ent_per_tirage_garde() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    RAISE EXCEPTION '% : la trace d''un tirage ne se modifie ni ne se supprime', TG_TABLE_NAME USING ERRCODE = '23514';
END;
$$;
DROP TRIGGER IF EXISTS ent_per_tirage_garde_trg ON public.ent_per_tirage;
CREATE TRIGGER ent_per_tirage_garde_trg BEFORE UPDATE OR DELETE ON public.ent_per_tirage
    FOR EACH ROW EXECUTE FUNCTION public.ent_per_tirage_garde();
DROP TRIGGER IF EXISTS ent_per_tirage_rang_garde_trg ON public.ent_per_tirage_rang;
CREATE TRIGGER ent_per_tirage_rang_garde_trg BEFORE UPDATE OR DELETE ON public.ent_per_tirage_rang
    FOR EACH ROW EXECUTE FUNCTION public.ent_per_tirage_garde();

SELECT public.ent_rls_poser(ARRAY[
    'ent_per_organisateur', 'ent_per_critere', 'ent_per_reglage', 'ent_per_tirage', 'ent_per_tirage_rang']);
