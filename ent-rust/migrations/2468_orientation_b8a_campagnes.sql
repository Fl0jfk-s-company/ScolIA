-- 2468 — Socle 23, lot B8a : orientation, campagnes (`23_BULLETINS.md` §9.1, §9.2, §17.7, §21, §23.2).
-- Contenu : destinations (le catalogue de l'établissement : niveaux, voies, séries, formations, maintien), campagnes de
-- fiches de dialogue par niveau (reprise du module Next.js M10, NXF-01 à NXF-03), destinations proposées par campagne, étapes
-- datées, journal des transitions d'une campagne (ajout seul, écrit par un déclencheur).
-- La machine d'états d'une campagne est EN BASE : `brouillon → active ⇄ gelee → close → archivee`, `brouillon → archivee`
-- (abandon). La structure (destinations proposées, étapes) ne se modifie qu'en brouillon ; les dates d'une étape peuvent
-- être décalées tant que la campagne est brouillon ou active. Une campagne close ou archivée est verrouillée.
-- Écarts assumés avec le §21 : `libelle` ajouté à la campagne (la reconnaître dans une liste) ; `version` ajoutée ;
-- `orn_campagne_transition` ajoutée (journal). Le gel exige les procédures (lot B8b) : ici l'état `gelee` est seulement permis ; la clôture ne se fait qu'après le gel.
-- Aucun JSON, aucun BYTEA. Additive et rejouable. Les relations sont qualifiées `public.`.

-- ───────────────────────── 1. Destinations ─────────────────────────
CREATE TABLE IF NOT EXISTS public.orn_destination (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    code TEXT NOT NULL,
    libelle TEXT NOT NULL,
    nature TEXT NOT NULL,
    interne BOOLEAN NOT NULL DEFAULT true,
    offre_id UUID,
    niveau_cible_id UUID,
    ordre SMALLINT NOT NULL DEFAULT 0,
    archive_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT orn_destination_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT orn_destination_code_uq UNIQUE (etablissement_id, code),
    CONSTRAINT orn_destination_code_chk CHECK (code ~ '^[a-z][a-z0-9_]{1,39}$'),
    CONSTRAINT orn_destination_libelle_chk CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120),
    CONSTRAINT orn_destination_niveau_fk FOREIGN KEY (niveau_cible_id, etablissement_id)
        REFERENCES public.ent_niveau (id, etablissement_id) ON DELETE RESTRICT,
    CONSTRAINT orn_destination_nature_chk CHECK (nature IN ('niveau', 'voie', 'serie', 'formation', 'maintien', 'autre'))
);

-- ───────────────────────── 2. Campagnes ─────────────────────────
CREATE TABLE IF NOT EXISTS public.orn_campagne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    niveau_id UUID NOT NULL,
    libelle TEXT NOT NULL,
    gabarit_code TEXT NOT NULL,
    mode TEXT NOT NULL,
    etat TEXT NOT NULL DEFAULT 'brouillon',
    close_le TIMESTAMPTZ,
    cree_par UUID NOT NULL REFERENCES public.ent_user (id),
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT orn_campagne_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT orn_campagne_annee_fk FOREIGN KEY (annee_id, etablissement_id)
        REFERENCES public.ent_annee_scolaire (id, etablissement_id) ON DELETE RESTRICT,
    CONSTRAINT orn_campagne_niveau_fk FOREIGN KEY (niveau_id, etablissement_id)
        REFERENCES public.ent_niveau (id, etablissement_id) ON DELETE RESTRICT,
    CONSTRAINT orn_campagne_libelle_chk CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120),
    CONSTRAINT orn_campagne_gabarit_chk CHECK (gabarit_code ~ '^[a-z][a-z0-9_]{1,39}$'),
    CONSTRAINT orn_campagne_mode_chk CHECK (mode IN ('famille_dabord', 'conseil_dabord')),
    CONSTRAINT orn_campagne_etat_chk CHECK (etat IN ('brouillon', 'active', 'gelee', 'close', 'archivee')),
    CONSTRAINT orn_campagne_close_chk CHECK (etat <> 'close' OR close_le IS NOT NULL),
    CONSTRAINT orn_campagne_close_seul_chk CHECK (etat IN ('close', 'archivee') OR close_le IS NULL)
);
-- Une seule campagne vivante par (année, niveau) : une campagne archivée n'empêche pas d'en recréer une.
CREATE UNIQUE INDEX IF NOT EXISTS orn_campagne_annee_niveau_uq
    ON public.orn_campagne (etablissement_id, annee_id, niveau_id) WHERE etat <> 'archivee';
CREATE INDEX IF NOT EXISTS orn_campagne_annee_idx ON public.orn_campagne (etablissement_id, annee_id);

-- ───────────────────────── 3. Destinations proposées par campagne ─────────────────────────
CREATE TABLE IF NOT EXISTS public.orn_campagne_destination (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    destination_id UUID NOT NULL,
    par_defaut BOOLEAN NOT NULL DEFAULT false,
    PRIMARY KEY (etablissement_id, campagne_id, destination_id),
    CONSTRAINT orn_campagne_destination_campagne_fk FOREIGN KEY (etablissement_id, campagne_id)
        REFERENCES public.orn_campagne (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT orn_campagne_destination_destination_fk FOREIGN KEY (etablissement_id, destination_id)
        REFERENCES public.orn_destination (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS orn_campagne_destination_defaut_uq
    ON public.orn_campagne_destination (etablissement_id, campagne_id) WHERE par_defaut;

-- ───────────────────────── 4. Étapes ─────────────────────────
CREATE TABLE IF NOT EXISTS public.orn_etape (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    nature TEXT NOT NULL,
    ordre SMALLINT NOT NULL,
    ouvre_le TIMESTAMPTZ NOT NULL,
    ferme_le TIMESTAMPTZ NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT orn_etape_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT orn_etape_campagne_fk FOREIGN KEY (etablissement_id, campagne_id)
        REFERENCES public.orn_campagne (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT orn_etape_nature_uq UNIQUE (etablissement_id, campagne_id, nature),
    CONSTRAINT orn_etape_ordre_uq UNIQUE (etablissement_id, campagne_id, ordre),
    CONSTRAINT orn_etape_nature_chk CHECK (nature IN (
        'demande_provisoire', 'avis_provisoire', 'demande_definitive', 'proposition', 'decision', 'acceptation', 'appel')),
    CONSTRAINT orn_etape_ordre_chk CHECK (ordre BETWEEN 1 AND 7),
    CONSTRAINT orn_etape_dates_chk CHECK (ferme_le > ouvre_le)
);

-- ───────────────────────── 5. Journal des transitions (ajout seul) ─────────────────────────
CREATE TABLE IF NOT EXISTS public.orn_campagne_transition (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    de TEXT,
    vers TEXT NOT NULL,
    motif TEXT,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT orn_campagne_transition_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT orn_campagne_transition_campagne_fk FOREIGN KEY (etablissement_id, campagne_id)
        REFERENCES public.orn_campagne (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS orn_campagne_transition_idx
    ON public.orn_campagne_transition (etablissement_id, campagne_id, cree_le);

CREATE OR REPLACE FUNCTION public.orn_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION '% : table en ajout seul', TG_TABLE_NAME USING ERRCODE = '23514';
END;
$$;
DROP TRIGGER IF EXISTS orn_campagne_transition_garde ON public.orn_campagne_transition;
CREATE TRIGGER orn_campagne_transition_garde BEFORE UPDATE OR DELETE ON public.orn_campagne_transition
    FOR EACH ROW EXECUTE FUNCTION public.orn_ajout_seul();

-- ───────────────────────── 6. Machine d'états d'une campagne ─────────────────────────
CREATE OR REPLACE FUNCTION public.orn_campagne_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    ok BOOLEAN;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'orn_campagne : une campagne ne se supprime pas, elle s''archive' USING ERRCODE = '23514';
    END IF;
    IF NEW.etat IS DISTINCT FROM OLD.etat THEN
        ok := (OLD.etat = 'brouillon' AND NEW.etat IN ('active', 'archivee'))
           OR (OLD.etat = 'active' AND NEW.etat = 'gelee')
           OR (OLD.etat = 'gelee' AND NEW.etat IN ('active', 'close'))
           OR (OLD.etat = 'close' AND NEW.etat = 'archivee');
        IF NOT ok THEN
            RAISE EXCEPTION 'orn_campagne : transition % -> % interdite', OLD.etat, NEW.etat USING ERRCODE = '23514';
        END IF;
        IF NEW.etat = 'close' AND NEW.close_le IS NULL THEN
            NEW.close_le := now();
        END IF;
        INSERT INTO public.orn_campagne_transition (etablissement_id, campagne_id, de, vers)
        VALUES (NEW.etablissement_id, NEW.id, OLD.etat, NEW.etat);
    ELSIF OLD.etat IN ('close', 'archivee') THEN
        RAISE EXCEPTION 'orn_campagne : campagne % verrouillée', OLD.etat USING ERRCODE = '23514';
    ELSIF OLD.etat <> 'brouillon' AND (NEW.annee_id <> OLD.annee_id OR NEW.niveau_id <> OLD.niveau_id
            OR NEW.mode <> OLD.mode OR NEW.gabarit_code <> OLD.gabarit_code) THEN
        RAISE EXCEPTION 'orn_campagne : année, niveau, mode et gabarit ne changent qu''en brouillon' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS orn_campagne_garde ON public.orn_campagne;
CREATE TRIGGER orn_campagne_garde BEFORE UPDATE OR DELETE ON public.orn_campagne
    FOR EACH ROW EXECUTE FUNCTION public.orn_campagne_garde();

CREATE OR REPLACE FUNCTION public.orn_campagne_naissance() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF NEW.etat <> 'brouillon' THEN
        RAISE EXCEPTION 'orn_campagne : une campagne naît en brouillon' USING ERRCODE = '23514';
    END IF;
    INSERT INTO public.orn_campagne_transition (etablissement_id, campagne_id, de, vers)
    VALUES (NEW.etablissement_id, NEW.id, NULL, NEW.etat);
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS orn_campagne_naissance ON public.orn_campagne;
CREATE TRIGGER orn_campagne_naissance AFTER INSERT ON public.orn_campagne
    FOR EACH ROW EXECUTE FUNCTION public.orn_campagne_naissance();

-- La structure (destinations proposées, étapes) : insertions et suppressions en brouillon seulement ; les dates d'une
-- étape se décalent en brouillon ou en campagne active.
CREATE OR REPLACE FUNCTION public.orn_structure_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    camp UUID;
    etab UUID;
    e TEXT;
BEGIN
    IF TG_OP = 'UPDATE' AND (NEW.campagne_id IS DISTINCT FROM OLD.campagne_id
            OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id) THEN
        RAISE EXCEPTION '% : une ligne ne change pas de campagne', TG_TABLE_NAME USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'DELETE' THEN
        camp := OLD.campagne_id; etab := OLD.etablissement_id;
    ELSE
        camp := NEW.campagne_id; etab := NEW.etablissement_id;
    END IF;
    SELECT etat INTO e FROM public.orn_campagne WHERE etablissement_id = etab AND id = camp FOR SHARE;
    IF e IS NULL OR e = 'brouillon' THEN
        IF TG_OP = 'DELETE' THEN
            RETURN OLD;
        END IF;
        RETURN NEW;
    END IF;
    IF TG_TABLE_NAME = 'orn_etape' AND TG_OP = 'UPDATE' AND e = 'active' THEN
        IF NEW.nature = OLD.nature AND NEW.ordre = OLD.ordre AND NEW.campagne_id = OLD.campagne_id THEN
            RETURN NEW;
        END IF;
    END IF;
    RAISE EXCEPTION '% : la structure de la campagne ne change qu''en brouillon (état %)', TG_TABLE_NAME, e
        USING ERRCODE = '23514';
END;
$$;
DROP TRIGGER IF EXISTS orn_etape_garde ON public.orn_etape;
CREATE TRIGGER orn_etape_garde BEFORE INSERT OR UPDATE OR DELETE ON public.orn_etape
    FOR EACH ROW EXECUTE FUNCTION public.orn_structure_garde();
DROP TRIGGER IF EXISTS orn_campagne_destination_garde ON public.orn_campagne_destination;
CREATE TRIGGER orn_campagne_destination_garde BEFORE INSERT OR UPDATE OR DELETE ON public.orn_campagne_destination
    FOR EACH ROW EXECUTE FUNCTION public.orn_structure_garde();

SELECT ent_rls_poser(ARRAY['orn_destination', 'orn_campagne', 'orn_campagne_destination', 'orn_etape', 'orn_campagne_transition']);
