-- 2443 — Socle 22, lot C1 : référentiels de l'établissement, versionnés (`22_COMPETENCES.md` §21, CMP-101 à CMP-109,
-- R-C2, R-C3, R-C17). Un référentiel (par discipline, ou de diplôme) a des VERSIONS : un brouillon se modifie, une version
-- publiée ne change plus, une version retirée n'est plus proposée. Un élément retiré reste lisible (R-C17). Chaque item
-- d'un référentiel d'établissement est rattaché à une composante du socle (R-C2), contrôlé à la publication.
-- Additive et rejouable ; RLS posée ; aucune colonne JSON.

CREATE TABLE IF NOT EXISTS public.cmp_referentiel (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    origine TEXT NOT NULL CHECK (origine IN ('etablissement', 'diplome')),
    code TEXT NOT NULL CHECK (code ~ '^[A-Za-z0-9._-]{1,40}$'),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 160),
    matiere_id UUID,
    diplome_code TEXT CHECK (diplome_code IS NULL OR char_length(diplome_code) BETWEEN 1 AND 40),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cmp_referentiel_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cmp_referentiel_code_uq UNIQUE (etablissement_id, code),
    CONSTRAINT cmp_referentiel_diplome_chk CHECK ((origine = 'diplome') = (diplome_code IS NOT NULL)),
    CONSTRAINT cmp_referentiel_matiere_fk FOREIGN KEY (etablissement_id, matiere_id)
        REFERENCES public.ent_matiere (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.cmp_referentiel_version (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    referentiel_id UUID NOT NULL,
    numero INTEGER NOT NULL CHECK (numero >= 1),
    etat TEXT NOT NULL DEFAULT 'brouillon' CHECK (etat IN ('brouillon', 'publiee', 'retiree')),
    valable_du DATE,
    valable_au DATE,
    publie_par UUID,
    publie_le TIMESTAMPTZ,
    retire_par UUID,
    retire_le TIMESTAMPTZ,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cmp_referentiel_version_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cmp_referentiel_version_numero_uq UNIQUE (etablissement_id, referentiel_id, numero),
    CONSTRAINT cmp_referentiel_version_ref_fk FOREIGN KEY (etablissement_id, referentiel_id)
        REFERENCES public.cmp_referentiel (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT cmp_referentiel_version_etat_chk CHECK (
        (etat = 'brouillon' AND publie_le IS NULL AND retire_le IS NULL)
        OR (etat = 'publiee' AND publie_le IS NOT NULL AND publie_par IS NOT NULL AND valable_du IS NOT NULL AND retire_le IS NULL)
        OR (etat = 'retiree' AND publie_le IS NOT NULL AND retire_le IS NOT NULL AND retire_par IS NOT NULL)),
    CONSTRAINT cmp_referentiel_version_dates_chk CHECK (valable_au IS NULL OR valable_du IS NULL OR valable_au >= valable_du)
);
-- Un seul brouillon à la fois par référentiel, une seule version publiée à la fois.
CREATE UNIQUE INDEX IF NOT EXISTS cmp_referentiel_version_brouillon_uq
    ON public.cmp_referentiel_version (etablissement_id, referentiel_id) WHERE etat = 'brouillon';
CREATE UNIQUE INDEX IF NOT EXISTS cmp_referentiel_version_publiee_uq
    ON public.cmp_referentiel_version (etablissement_id, referentiel_id) WHERE etat = 'publiee';

CREATE TABLE IF NOT EXISTS public.cmp_element (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    version_id UUID NOT NULL,
    parent_id UUID,
    nature TEXT NOT NULL CHECK (nature IN ('bloc', 'competence', 'item')),
    code TEXT NOT NULL CHECK (code ~ '^[A-Za-z0-9._-]{1,40}$'),
    libelle_officiel TEXT NOT NULL CHECK (char_length(btrim(libelle_officiel)) BETWEEN 1 AND 300),
    libelle_famille TEXT CHECK (libelle_famille IS NULL OR char_length(btrim(libelle_famille)) BETWEEN 1 AND 300),
    composante_id UUID REFERENCES public.ref_cmp_composante (id),
    adapte BOOLEAN NOT NULL DEFAULT false,
    ordre INTEGER NOT NULL DEFAULT 0,
    retire_le TIMESTAMPTZ,
    retire_par UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cmp_element_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cmp_element_code_uq UNIQUE (etablissement_id, version_id, code),
    CONSTRAINT cmp_element_version_fk FOREIGN KEY (etablissement_id, version_id)
        REFERENCES public.cmp_referentiel_version (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT cmp_element_parent_fk FOREIGN KEY (etablissement_id, parent_id)
        REFERENCES public.cmp_element (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT cmp_element_retire_chk CHECK ((retire_le IS NULL) = (retire_par IS NULL)),
    CONSTRAINT cmp_element_parent_chk CHECK (parent_id IS NULL OR parent_id <> id)
);
CREATE INDEX IF NOT EXISTS cmp_element_version_idx ON public.cmp_element (etablissement_id, version_id, ordre);

CREATE TABLE IF NOT EXISTS public.cmp_element_niveau (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    element_id UUID NOT NULL,
    niveau_id UUID NOT NULL,
    PRIMARY KEY (etablissement_id, element_id, niveau_id),
    CONSTRAINT cmp_element_niveau_element_fk FOREIGN KEY (etablissement_id, element_id)
        REFERENCES public.cmp_element (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT cmp_element_niveau_niveau_fk FOREIGN KEY (etablissement_id, niveau_id)
        REFERENCES public.ent_niveau (etablissement_id, id) ON DELETE RESTRICT
);

-- Journal des gestes sur un référentiel (création, brouillon, publication, retrait d'élément) : ajout seul.
CREATE TABLE IF NOT EXISTS public.cmp_referentiel_journal (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    referentiel_id UUID NOT NULL,
    version_id UUID,
    element_id UUID,
    geste TEXT NOT NULL CHECK (geste IN ('cree', 'brouillon_ouvert', 'publie', 'retire', 'element_retire')),
    auteur_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cmp_referentiel_journal_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cmp_referentiel_journal_ref_fk FOREIGN KEY (etablissement_id, referentiel_id)
        REFERENCES public.cmp_referentiel (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS cmp_referentiel_journal_idx
    ON public.cmp_referentiel_journal (etablissement_id, referentiel_id, cree_le);
DROP TRIGGER IF EXISTS cmp_referentiel_journal_garde ON public.cmp_referentiel_journal;
CREATE TRIGGER cmp_referentiel_journal_garde BEFORE UPDATE OR DELETE ON public.cmp_referentiel_journal
    FOR EACH ROW EXECUTE FUNCTION public.cmp_ajout_seul();

-- ── Gardes ───────────────────────────────────────────────────────────────────────────────────────────────────────────
-- Un référentiel ne s'efface pas ; son contenu (origine, code, matière) ne change pas ; le libellé se corrige.
CREATE OR REPLACE FUNCTION public.cmp_referentiel_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'cmp_referentiel : un référentiel ne s''efface pas' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.origine IS DISTINCT FROM OLD.origine OR NEW.code IS DISTINCT FROM OLD.code
       OR NEW.matiere_id IS DISTINCT FROM OLD.matiere_id OR NEW.diplome_code IS DISTINCT FROM OLD.diplome_code
       OR NEW.cree_par IS DISTINCT FROM OLD.cree_par OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'cmp_referentiel : seul le libellé d''un référentiel se corrige' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS cmp_referentiel_garde ON public.cmp_referentiel;
CREATE TRIGGER cmp_referentiel_garde BEFORE UPDATE OR DELETE ON public.cmp_referentiel
    FOR EACH ROW EXECUTE FUNCTION public.cmp_referentiel_garde();

-- Une version : brouillon → publiée → retirée, dans cet ordre ; le reste ne change pas (R-C3). À la publication, tout item
-- d'un référentiel d'établissement porte une composante du socle (R-C2) et la version a au moins un élément.
CREATE OR REPLACE FUNCTION public.cmp_referentiel_version_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_origine TEXT;
    v_sans_composante BIGINT;
    v_elements BIGINT;
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF OLD.etat <> 'brouillon' THEN
            RAISE EXCEPTION 'cmp_referentiel_version : une version publiée ne s''efface pas (R-C3)' USING ERRCODE = '23514';
        END IF;
        RETURN OLD;
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.referentiel_id IS DISTINCT FROM OLD.referentiel_id OR NEW.numero IS DISTINCT FROM OLD.numero
       OR NEW.cree_par IS DISTINCT FROM OLD.cree_par OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'cmp_referentiel_version : l''identité d''une version ne change pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.etat = 'brouillon' AND NEW.etat = 'publiee' THEN
        SELECT origine INTO v_origine FROM public.cmp_referentiel
         WHERE etablissement_id = NEW.etablissement_id AND id = NEW.referentiel_id;
        SELECT count(*) INTO v_elements FROM public.cmp_element
         WHERE etablissement_id = NEW.etablissement_id AND version_id = NEW.id;
        IF v_elements = 0 THEN
            RAISE EXCEPTION 'cmp_referentiel_version : une version sans élément ne se publie pas' USING ERRCODE = '23514';
        END IF;
        IF v_origine = 'etablissement' THEN
            SELECT count(*) INTO v_sans_composante FROM public.cmp_element
             WHERE etablissement_id = NEW.etablissement_id AND version_id = NEW.id
               AND nature = 'item' AND composante_id IS NULL;
            IF v_sans_composante > 0 THEN
                RAISE EXCEPTION 'cmp_referentiel_version : chaque item est rattaché à une composante du socle (R-C2)' USING ERRCODE = '23514';
            END IF;
        END IF;
        RETURN NEW;
    END IF;
    IF OLD.etat = 'publiee' AND NEW.etat = 'retiree'
       AND NEW.valable_du IS NOT DISTINCT FROM OLD.valable_du AND NEW.publie_le IS NOT DISTINCT FROM OLD.publie_le
       AND NEW.publie_par IS NOT DISTINCT FROM OLD.publie_par THEN
        RETURN NEW;
    END IF;
    IF NEW.etat = OLD.etat AND NEW.valable_du IS NOT DISTINCT FROM OLD.valable_du
       AND NEW.valable_au IS NOT DISTINCT FROM OLD.valable_au AND NEW.publie_le IS NOT DISTINCT FROM OLD.publie_le
       AND NEW.publie_par IS NOT DISTINCT FROM OLD.publie_par AND NEW.retire_le IS NOT DISTINCT FROM OLD.retire_le
       AND NEW.retire_par IS NOT DISTINCT FROM OLD.retire_par THEN
        RETURN NEW;
    END IF;
    RAISE EXCEPTION 'cmp_referentiel_version : transition interdite (%, %)', OLD.etat, NEW.etat USING ERRCODE = '23514';
END;
$$;
DROP TRIGGER IF EXISTS cmp_referentiel_version_garde ON public.cmp_referentiel_version;
CREATE TRIGGER cmp_referentiel_version_garde BEFORE UPDATE OR DELETE ON public.cmp_referentiel_version
    FOR EACH ROW EXECUTE FUNCTION public.cmp_referentiel_version_garde();

-- Un élément : libre dans un brouillon ; dans une version publiée, seul le RETRAIT (une fois) est permis (R-C3, R-C17).
CREATE OR REPLACE FUNCTION public.cmp_element_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_etat TEXT;
    v_origine TEXT;
    v_parent_version UUID;
BEGIN
    IF TG_OP = 'INSERT' THEN
        SELECT v.etat, r.origine INTO v_etat, v_origine
          FROM public.cmp_referentiel_version v
          JOIN public.cmp_referentiel r ON r.etablissement_id = v.etablissement_id AND r.id = v.referentiel_id
         WHERE v.etablissement_id = NEW.etablissement_id AND v.id = NEW.version_id;
        IF v_etat IS DISTINCT FROM 'brouillon' THEN
            RAISE EXCEPTION 'cmp_element : on n''ajoute un élément qu''à un brouillon (R-C3)' USING ERRCODE = '23514';
        END IF;
        IF NEW.retire_le IS NOT NULL THEN
            RAISE EXCEPTION 'cmp_element : un élément naît non retiré' USING ERRCODE = '23514';
        END IF;
        IF NEW.parent_id IS NOT NULL THEN
            SELECT version_id INTO v_parent_version FROM public.cmp_element
             WHERE etablissement_id = NEW.etablissement_id AND id = NEW.parent_id;
            IF v_parent_version IS DISTINCT FROM NEW.version_id THEN
                RAISE EXCEPTION 'cmp_element : le parent est dans la même version' USING ERRCODE = '23514';
            END IF;
        END IF;
        RETURN NEW;
    END IF;
    SELECT v.etat INTO v_etat FROM public.cmp_referentiel_version v
     WHERE v.etablissement_id = OLD.etablissement_id AND v.id = OLD.version_id;
    IF TG_OP = 'DELETE' THEN
        IF v_etat IS DISTINCT FROM 'brouillon' THEN
            RAISE EXCEPTION 'cmp_element : un élément d''une version publiée ne s''efface pas (R-C3, R-C17)' USING ERRCODE = '23514';
        END IF;
        RETURN OLD;
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.version_id IS DISTINCT FROM OLD.version_id OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'cmp_element : l''identité d''un élément ne change pas' USING ERRCODE = '23514';
    END IF;
    IF v_etat = 'brouillon' THEN
        RETURN NEW;
    END IF;
    -- Version publiée ou retirée : le retrait (null → daté, une fois) est le seul geste.
    IF OLD.retire_le IS NULL AND NEW.retire_le IS NOT NULL
       AND NEW.parent_id IS NOT DISTINCT FROM OLD.parent_id AND NEW.nature = OLD.nature AND NEW.code = OLD.code
       AND NEW.libelle_officiel = OLD.libelle_officiel AND NEW.libelle_famille IS NOT DISTINCT FROM OLD.libelle_famille
       AND NEW.composante_id IS NOT DISTINCT FROM OLD.composante_id AND NEW.adapte = OLD.adapte AND NEW.ordre = OLD.ordre THEN
        RETURN NEW;
    END IF;
    RAISE EXCEPTION 'cmp_element : un élément d''une version publiée ne change plus, il se retire (R-C3, R-C17)' USING ERRCODE = '23514';
END;
$$;
DROP TRIGGER IF EXISTS cmp_element_garde ON public.cmp_element;
CREATE TRIGGER cmp_element_garde BEFORE INSERT OR UPDATE OR DELETE ON public.cmp_element
    FOR EACH ROW EXECUTE FUNCTION public.cmp_element_garde();

-- Niveaux concernés : modifiables seulement dans un brouillon.
CREATE OR REPLACE FUNCTION public.cmp_element_niveau_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_etat TEXT;
    v_etab UUID;
    v_element UUID;
BEGIN
    v_etab := COALESCE(NEW.etablissement_id, OLD.etablissement_id);
    v_element := COALESCE(NEW.element_id, OLD.element_id);
    SELECT v.etat INTO v_etat
      FROM public.cmp_element e
      JOIN public.cmp_referentiel_version v ON v.etablissement_id = e.etablissement_id AND v.id = e.version_id
     WHERE e.etablissement_id = v_etab AND e.id = v_element;
    -- Élément déjà effacé (suppression en cascade d'un brouillon) : rien à contrôler.
    IF v_etat IS NULL OR v_etat = 'brouillon' THEN
        RETURN COALESCE(NEW, OLD);
    END IF;
    RAISE EXCEPTION 'cmp_element_niveau : les niveaux d''un élément publié ne changent plus (R-C3)' USING ERRCODE = '23514';
END;
$$;
DROP TRIGGER IF EXISTS cmp_element_niveau_garde ON public.cmp_element_niveau;
CREATE TRIGGER cmp_element_niveau_garde BEFORE INSERT OR UPDATE OR DELETE ON public.cmp_element_niveau
    FOR EACH ROW EXECUTE FUNCTION public.cmp_element_niveau_garde();

SELECT ent_rls_poser(ARRAY['cmp_referentiel', 'cmp_referentiel_version', 'cmp_element', 'cmp_element_niveau', 'cmp_referentiel_journal']);
