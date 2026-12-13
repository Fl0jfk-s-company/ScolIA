-- 2761 — Socle 38 examens, lot EX2 « sessions, épreuves, publics, candidats » (`38_EXAMENS.md` §7, §20.2, §24 ; EXA-120 à 125, 130).
--
-- 1. `ent_exa_session` : une session d'examens (nature, période, règle de notes, état). États écrits dans l'ordre :
--    brouillon → planifiée, ou annulée avant l'organisation ; une session annulée ne change plus (R-EX5).
-- 2. `ent_exa_epreuve` : une épreuve (matière, nature, début, durée de base, matériel, anonymat) ; prévue ou annulée.
-- 3. `ent_exa_epreuve_public` : le public d'une épreuve (niveau, classe, groupe ou élève : une seule cible par ligne).
-- 4. `ent_exa_candidat` : le candidat calculé **à la date de l'épreuve** (R-EX4) ; retiré, jamais supprimé ; exemption motivée.
-- Additive et rejouable ; fonctions à `search_path` fixé ; RLS par `ent_rls_poser` ; aucune colonne JSON.

CREATE TABLE IF NOT EXISTS public.ent_exa_session (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('interne', 'nationale_locale', 'centre_national', 'certification')),
    gabarit_code TEXT CHECK (gabarit_code IS NULL OR gabarit_code ~ '^[a-z][a-z0-9_]{1,39}$'),
    titre TEXT NOT NULL CHECK (char_length(btrim(titre)) BETWEEN 1 AND 200),
    du DATE NOT NULL,
    au DATE NOT NULL,
    responsable_user_id UUID,
    regle_notes TEXT NOT NULL DEFAULT 'evaluation_commune_comptee'
        CHECK (regle_notes IN ('evaluation_commune_comptee', 'evaluation_commune_non_comptee', 'hors_carnet')),
    etat TEXT NOT NULL DEFAULT 'brouillon' CHECK (etat IN ('brouillon', 'planifiee', 'annulee')),
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    annulee_par UUID,
    annulee_le TIMESTAMPTZ,
    CONSTRAINT ent_exa_session_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_session_dates_chk CHECK (au >= du),
    CONSTRAINT ent_exa_session_annulee_chk CHECK ((etat = 'annulee') = (annulee_le IS NOT NULL AND annulee_par IS NOT NULL)),
    CONSTRAINT ent_exa_session_annee_fk FOREIGN KEY (etablissement_id, annee_id)
        REFERENCES public.ent_annee_scolaire (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_exa_session_titre_uq
    ON public.ent_exa_session (etablissement_id, annee_id, lower(btrim(titre))) WHERE etat <> 'annulee';
CREATE INDEX IF NOT EXISTS ent_exa_session_annee_idx ON public.ent_exa_session (etablissement_id, annee_id, du);

CREATE TABLE IF NOT EXISTS public.ent_exa_epreuve (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    session_id UUID NOT NULL,
    matiere_id UUID,
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 200),
    nature TEXT NOT NULL CHECK (nature IN ('ecrit', 'oral', 'pratique', 'qcm', 'numerique')),
    debut TIMESTAMPTZ NOT NULL,
    duree_minutes SMALLINT NOT NULL CHECK (duree_minutes BETWEEN 5 AND 720),
    materiel TEXT CHECK (materiel IS NULL OR char_length(materiel) <= 600),
    anonymat BOOLEAN NOT NULL DEFAULT false,
    etat TEXT NOT NULL DEFAULT 'prevue' CHECK (etat IN ('prevue', 'annulee')),
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    annulee_le TIMESTAMPTZ,
    annulee_motif TEXT CHECK (annulee_motif IS NULL OR char_length(btrim(annulee_motif)) BETWEEN 1 AND 300),
    CONSTRAINT ent_exa_epreuve_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_epreuve_annulee_chk CHECK ((etat = 'annulee') = (annulee_le IS NOT NULL AND annulee_motif IS NOT NULL)),
    CONSTRAINT ent_exa_epreuve_session_fk FOREIGN KEY (etablissement_id, session_id)
        REFERENCES public.ent_exa_session (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_epreuve_matiere_fk FOREIGN KEY (matiere_id, etablissement_id)
        REFERENCES public.ent_matiere (id, etablissement_id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_exa_epreuve_session_idx ON public.ent_exa_epreuve (etablissement_id, session_id, debut);

CREATE TABLE IF NOT EXISTS public.ent_exa_epreuve_public (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    epreuve_id UUID NOT NULL,
    niveau_id UUID,
    classe_id UUID,
    groupe_id UUID,
    eleve_id UUID,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_epreuve_public_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_epreuve_public_cible_chk CHECK (
        (niveau_id IS NOT NULL)::int + (classe_id IS NOT NULL)::int + (groupe_id IS NOT NULL)::int + (eleve_id IS NOT NULL)::int = 1),
    CONSTRAINT ent_exa_epreuve_public_epreuve_fk FOREIGN KEY (etablissement_id, epreuve_id)
        REFERENCES public.ent_exa_epreuve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_epreuve_public_niveau_fk FOREIGN KEY (niveau_id, etablissement_id)
        REFERENCES public.ent_niveau (id, etablissement_id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_epreuve_public_classe_fk FOREIGN KEY (classe_id, etablissement_id)
        REFERENCES public.ent_classe (id, etablissement_id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_epreuve_public_groupe_fk FOREIGN KEY (groupe_id, etablissement_id)
        REFERENCES public.ent_groupe (id, etablissement_id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_epreuve_public_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_exa_epreuve_public_cible_uq ON public.ent_exa_epreuve_public
    (etablissement_id, epreuve_id, COALESCE(niveau_id, classe_id, groupe_id, eleve_id));

CREATE TABLE IF NOT EXISTS public.ent_exa_candidat (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    epreuve_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    statut TEXT NOT NULL DEFAULT 'inscrit' CHECK (statut IN ('inscrit', 'exempte')),
    motif_exemption TEXT CHECK (motif_exemption IS NULL OR char_length(btrim(motif_exemption)) BETWEEN 1 AND 400),
    exempte_par UUID,
    exempte_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_le TIMESTAMPTZ,
    CONSTRAINT ent_exa_candidat_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_candidat_exemption_chk CHECK (
        (statut = 'exempte') = (motif_exemption IS NOT NULL AND exempte_par IS NOT NULL AND exempte_le IS NOT NULL)),
    CONSTRAINT ent_exa_candidat_epreuve_fk FOREIGN KEY (etablissement_id, epreuve_id)
        REFERENCES public.ent_exa_epreuve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_candidat_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_exa_candidat_vivant_uq
    ON public.ent_exa_candidat (etablissement_id, epreuve_id, eleve_id) WHERE retire_le IS NULL;
CREATE INDEX IF NOT EXISTS ent_exa_candidat_eleve_idx ON public.ent_exa_candidat (etablissement_id, eleve_id);

-- Gardes ---------------------------------------------------------------------------------------------------------

CREATE OR REPLACE FUNCTION public.ent_exa_session_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' OR OLD.etat = 'annulee'
       OR NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.annee_id IS DISTINCT FROM OLD.annee_id OR NEW.nature IS DISTINCT FROM OLD.nature
       OR NEW.cree_par IS DISTINCT FROM OLD.cree_par OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'ent_exa_session : une session ne se supprime pas, et une session annulée ne change plus' USING ERRCODE = '23514';
    END IF;
    IF NEW.etat IS DISTINCT FROM OLD.etat AND NOT (
           (OLD.etat = 'brouillon' AND NEW.etat IN ('planifiee', 'annulee'))
        OR (OLD.etat = 'planifiee' AND NEW.etat = 'annulee')) THEN
        RAISE EXCEPTION 'ent_exa_session : transition d''état interdite (% vers %)', OLD.etat, NEW.etat USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_session_garde_trg ON public.ent_exa_session;
CREATE TRIGGER ent_exa_session_garde_trg BEFORE UPDATE OR DELETE ON public.ent_exa_session
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_session_garde();

CREATE OR REPLACE FUNCTION public.ent_exa_epreuve_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_etat TEXT;
BEGIN
    SELECT s.etat INTO v_etat FROM public.ent_exa_session s
     WHERE s.etablissement_id = COALESCE(NEW.etablissement_id, OLD.etablissement_id)
       AND s.id = COALESCE(NEW.session_id, OLD.session_id);
    IF TG_OP = 'INSERT' THEN
        IF v_etat IS DISTINCT FROM 'brouillon' AND v_etat IS DISTINCT FROM 'planifiee' THEN
            RAISE EXCEPTION 'ent_exa_epreuve : la session n''accepte plus d''épreuve' USING ERRCODE = '23514';
        END IF;
        RETURN NEW;
    END IF;
    IF TG_OP = 'DELETE' OR OLD.etat = 'annulee'
       OR NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.session_id IS DISTINCT FROM OLD.session_id OR NEW.cree_par IS DISTINCT FROM OLD.cree_par
       OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'ent_exa_epreuve : une épreuve ne se supprime pas, et une épreuve annulée ne change plus' USING ERRCODE = '23514';
    END IF;
    IF NEW.etat IS DISTINCT FROM OLD.etat AND NEW.etat <> 'annulee' THEN
        RAISE EXCEPTION 'ent_exa_epreuve : transition d''état interdite' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_epreuve_garde_trg ON public.ent_exa_epreuve;
CREATE TRIGGER ent_exa_epreuve_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_epreuve
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_epreuve_garde();

-- Le public est modifiable tant que l'épreuve est prévue ; il ne s'écrit plus sur une épreuve annulée.
CREATE OR REPLACE FUNCTION public.ent_exa_epreuve_public_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_etat TEXT;
BEGIN
    IF TG_OP = 'UPDATE' THEN
        RAISE EXCEPTION 'ent_exa_epreuve_public : une ligne de public se retire et se rajoute, elle ne change pas' USING ERRCODE = '23514';
    END IF;
    SELECT e.etat INTO v_etat FROM public.ent_exa_epreuve e
     WHERE e.etablissement_id = COALESCE(NEW.etablissement_id, OLD.etablissement_id)
       AND e.id = COALESCE(NEW.epreuve_id, OLD.epreuve_id);
    IF v_etat IS DISTINCT FROM 'prevue' THEN
        RAISE EXCEPTION 'ent_exa_epreuve_public : l''épreuve n''est plus prévue' USING ERRCODE = '23514';
    END IF;
    RETURN COALESCE(NEW, OLD);
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_epreuve_public_garde_trg ON public.ent_exa_epreuve_public;
CREATE TRIGGER ent_exa_epreuve_public_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_epreuve_public
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_epreuve_public_garde();

-- Un candidat se retire (retire_le) ou s'exempte (une fois, avec motif) ; il ne se supprime pas.
CREATE OR REPLACE FUNCTION public.ent_exa_candidat_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.statut <> 'inscrit' OR NEW.retire_le IS NOT NULL THEN
            RAISE EXCEPTION 'ent_exa_candidat : un candidat naît inscrit' USING ERRCODE = '23514';
        END IF;
        RETURN NEW;
    END IF;
    IF TG_OP = 'DELETE' OR OLD.retire_le IS NOT NULL
       OR NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.epreuve_id IS DISTINCT FROM OLD.epreuve_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id
       OR NEW.cree_le IS DISTINCT FROM OLD.cree_le
       OR (OLD.statut = 'exempte' AND (NEW.statut IS DISTINCT FROM OLD.statut OR NEW.motif_exemption IS DISTINCT FROM OLD.motif_exemption
                                       OR NEW.exempte_par IS DISTINCT FROM OLD.exempte_par OR NEW.exempte_le IS DISTINCT FROM OLD.exempte_le)) THEN
        RAISE EXCEPTION 'ent_exa_candidat : un candidat se retire ou s''exempte, il ne se supprime ni ne se réécrit' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_candidat_garde_trg ON public.ent_exa_candidat;
CREATE TRIGGER ent_exa_candidat_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_candidat
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_candidat_garde();

SELECT public.ent_rls_poser(ARRAY['ent_exa_session', 'ent_exa_epreuve', 'ent_exa_epreuve_public', 'ent_exa_candidat']);
