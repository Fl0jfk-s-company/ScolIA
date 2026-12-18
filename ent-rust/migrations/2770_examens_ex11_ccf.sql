-- 2770 — Socle 38 examens, lot EX11 « CCF, chef-d'œuvre, procès-verbaux » (`38_EXAMENS.md` §12.3 ; EXA-300 à 308, R-EX21, R-EX22).
--
-- Une seule mécanique de CCF : le socle 51 (CCF de BTS, PBA3) s'appuiera sur ces tables, sans les dupliquer.
-- 1. `ent_exa_ccf_habilitation` : qui est habilité à évaluer en CCF, pour quelle discipline, sur quelle période (décision de la direction).
-- 2. `ent_exa_ccf_situation` : une situation d'évaluation (CCF, élaboration de chef-d'œuvre, oral de chef-d'œuvre) rattachée à une épreuve ;
--    une situation de remplacement pointe la situation remplacée et partage sa lignée. États : prévue → évaluée → PV arrêté.
-- 3. `ent_exa_ccf_evaluateur`, `ent_exa_ccf_critere` : évaluateurs (habilités) et grille de la situation.
-- 4. `ent_exa_ccf_evaluation` (+ `_critere`) : une évaluation par candidat ; une seule note retenue par lignée (un remplacement ne double pas la note).
-- 5. `ent_exa_ccf_pv_signature` : signature du PV par chaque évaluateur (ajout seul). Transmission : une déclaration, jamais une preuve (R-EX22).
-- Additive et rejouable ; fonctions à `search_path` fixé ; RLS par `ent_rls_poser` ; aucune colonne JSON.

CREATE TABLE IF NOT EXISTS public.ent_exa_ccf_habilitation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    user_id UUID NOT NULL,
    discipline TEXT NOT NULL CHECK (discipline ~ '^[a-z][a-z0-9_]{1,39}$'),
    valide_du DATE NOT NULL,
    valide_au DATE,
    declare_par UUID NOT NULL,
    declare_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_ccf_habilitation_periode_chk CHECK (valide_au IS NULL OR valide_au >= valide_du),
    CONSTRAINT ent_exa_ccf_habilitation_uq UNIQUE (etablissement_id, user_id, discipline, valide_du)
);

CREATE TABLE IF NOT EXISTS public.ent_exa_ccf_situation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    epreuve_id UUID NOT NULL,
    genre TEXT NOT NULL DEFAULT 'ccf' CHECK (genre IN ('ccf', 'chef_oeuvre_elaboration', 'chef_oeuvre_oral')),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 200),
    discipline TEXT NOT NULL CHECK (discipline ~ '^[a-z][a-z0-9_]{1,39}$'),
    prevue_le TIMESTAMPTZ NOT NULL,
    lignee_id UUID NOT NULL,
    remplace_id UUID,
    etat TEXT NOT NULL DEFAULT 'prevue' CHECK (etat IN ('prevue', 'pv_arrete')),
    pv_empreinte TEXT CHECK (pv_empreinte IS NULL OR pv_empreinte ~ '^[0-9a-f]{64}$'),
    pv_arrete_par UUID,
    pv_arrete_le TIMESTAMPTZ,
    transmission_declaree_par UUID,
    transmission_declaree_le TIMESTAMPTZ,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_ccf_situation_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_ccf_situation_pv_chk CHECK ((etat = 'pv_arrete') = (pv_arrete_le IS NOT NULL) AND (pv_arrete_le IS NULL) = (pv_arrete_par IS NULL) AND (pv_arrete_le IS NULL) = (pv_empreinte IS NULL)),
    CONSTRAINT ent_exa_ccf_situation_transmission_chk CHECK ((transmission_declaree_le IS NULL) = (transmission_declaree_par IS NULL) AND (transmission_declaree_le IS NULL OR etat = 'pv_arrete')),
    CONSTRAINT ent_exa_ccf_situation_epreuve_fk FOREIGN KEY (etablissement_id, epreuve_id)
        REFERENCES public.ent_exa_epreuve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_ccf_situation_remplace_fk FOREIGN KEY (etablissement_id, remplace_id)
        REFERENCES public.ent_exa_ccf_situation (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_exa_ccf_situation_epreuve_idx ON public.ent_exa_ccf_situation (etablissement_id, epreuve_id, prevue_le);

CREATE TABLE IF NOT EXISTS public.ent_exa_ccf_evaluateur (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    situation_id UUID NOT NULL,
    user_id UUID NOT NULL,
    ajoute_par UUID NOT NULL,
    ajoute_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_ccf_evaluateur_uq UNIQUE (etablissement_id, situation_id, user_id),
    CONSTRAINT ent_exa_ccf_evaluateur_fk FOREIGN KEY (etablissement_id, situation_id)
        REFERENCES public.ent_exa_ccf_situation (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_exa_ccf_critere (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    situation_id UUID NOT NULL,
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 160),
    maximum NUMERIC(5, 2) NOT NULL CHECK (maximum > 0),
    ordre SMALLINT NOT NULL DEFAULT 0,
    CONSTRAINT ent_exa_ccf_critere_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_ccf_critere_fk FOREIGN KEY (etablissement_id, situation_id)
        REFERENCES public.ent_exa_ccf_situation (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_exa_ccf_evaluation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    situation_id UUID NOT NULL,
    lignee_id UUID NOT NULL,
    candidat_id UUID NOT NULL,
    statut TEXT NOT NULL CHECK (statut IN ('evalue', 'absent_justifie', 'dispense')),
    note NUMERIC(4, 2) CHECK (note IS NULL OR note BETWEEN 0 AND 20),
    motif TEXT CHECK (motif IS NULL OR char_length(btrim(motif)) BETWEEN 1 AND 300),
    evalue_par UUID NOT NULL,
    evalue_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_ccf_evaluation_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_ccf_evaluation_cand_uq UNIQUE (etablissement_id, situation_id, candidat_id),
    CONSTRAINT ent_exa_ccf_evaluation_note_chk CHECK ((statut = 'evalue') = (note IS NOT NULL)),
    CONSTRAINT ent_exa_ccf_evaluation_motif_chk CHECK (statut = 'evalue' OR motif IS NOT NULL),
    CONSTRAINT ent_exa_ccf_evaluation_situation_fk FOREIGN KEY (etablissement_id, situation_id)
        REFERENCES public.ent_exa_ccf_situation (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_ccf_evaluation_candidat_fk FOREIGN KEY (etablissement_id, candidat_id)
        REFERENCES public.ent_exa_candidat (etablissement_id, id) ON DELETE RESTRICT
);
-- Une seule note retenue par lignée de situations et par candidat : un remplacement ne double pas la note.
CREATE UNIQUE INDEX IF NOT EXISTS ent_exa_ccf_evaluation_lignee_uq ON public.ent_exa_ccf_evaluation (etablissement_id, lignee_id, candidat_id) WHERE statut = 'evalue';

CREATE TABLE IF NOT EXISTS public.ent_exa_ccf_evaluation_critere (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    evaluation_id UUID NOT NULL,
    critere_id UUID NOT NULL,
    points NUMERIC(5, 2) NOT NULL CHECK (points >= 0),
    CONSTRAINT ent_exa_ccf_evaluation_critere_uq UNIQUE (etablissement_id, evaluation_id, critere_id),
    CONSTRAINT ent_exa_ccf_evaluation_critere_eval_fk FOREIGN KEY (etablissement_id, evaluation_id)
        REFERENCES public.ent_exa_ccf_evaluation (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_ccf_evaluation_critere_crit_fk FOREIGN KEY (etablissement_id, critere_id)
        REFERENCES public.ent_exa_ccf_critere (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_exa_ccf_pv_signature (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    situation_id UUID NOT NULL,
    user_id UUID NOT NULL,
    signe_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_ccf_pv_signature_uq UNIQUE (etablissement_id, situation_id, user_id),
    CONSTRAINT ent_exa_ccf_pv_signature_fk FOREIGN KEY (etablissement_id, situation_id)
        REFERENCES public.ent_exa_ccf_situation (etablissement_id, id) ON DELETE RESTRICT
);

-- Situation : le rattachement ne change pas ; la lignée est celle de la situation remplacée ; le PV arrêté fige tout ;
-- l'état avance une fois, prévue → PV arrêté ; jamais supprimée.
CREATE OR REPLACE FUNCTION public.ent_exa_ccf_situation_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_lignee UUID;
    v_epreuve UUID;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_exa_ccf_situation : une situation ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'INSERT' THEN
        IF NEW.remplace_id IS NULL THEN
            IF NEW.lignee_id <> NEW.id THEN
                RAISE EXCEPTION 'ent_exa_ccf_situation : la lignée d''une situation d''origine est la sienne' USING ERRCODE = '23514';
            END IF;
        ELSE
            SELECT lignee_id, epreuve_id INTO v_lignee, v_epreuve FROM public.ent_exa_ccf_situation WHERE etablissement_id = NEW.etablissement_id AND id = NEW.remplace_id;
            IF v_lignee IS NULL OR NEW.lignee_id <> v_lignee OR NEW.epreuve_id <> v_epreuve THEN
                RAISE EXCEPTION 'ent_exa_ccf_situation : le remplacement partage la lignée et l''épreuve de la situation remplacée' USING ERRCODE = '23514';
            END IF;
        END IF;
        IF NEW.etat <> 'prevue' THEN
            RAISE EXCEPTION 'ent_exa_ccf_situation : une situation naît prévue' USING ERRCODE = '23514';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.epreuve_id IS DISTINCT FROM OLD.epreuve_id
       OR NEW.genre IS DISTINCT FROM OLD.genre OR NEW.discipline IS DISTINCT FROM OLD.discipline OR NEW.lignee_id IS DISTINCT FROM OLD.lignee_id
       OR NEW.remplace_id IS DISTINCT FROM OLD.remplace_id OR NEW.cree_par IS DISTINCT FROM OLD.cree_par THEN
        RAISE EXCEPTION 'ent_exa_ccf_situation : le rattachement d''une situation ne change pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.etat = 'pv_arrete' AND (NEW.etat <> OLD.etat OR NEW.pv_empreinte IS DISTINCT FROM OLD.pv_empreinte OR NEW.pv_arrete_le IS DISTINCT FROM OLD.pv_arrete_le
                                   OR NEW.libelle IS DISTINCT FROM OLD.libelle OR NEW.prevue_le IS DISTINCT FROM OLD.prevue_le
                                   OR (OLD.transmission_declaree_le IS NOT NULL AND NEW.transmission_declaree_le IS DISTINCT FROM OLD.transmission_declaree_le)) THEN
        RAISE EXCEPTION 'ent_exa_ccf_situation : procès-verbal arrêté, la situation est figée' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_ccf_situation_garde_trg ON public.ent_exa_ccf_situation;
CREATE TRIGGER ent_exa_ccf_situation_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_ccf_situation
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_ccf_situation_garde();

-- Évaluateur : habilité pour la discipline à la date prévue ; critères, évaluations et signatures : pas après le PV arrêté.
CREATE OR REPLACE FUNCTION public.ent_exa_ccf_evaluateur_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_disc TEXT;
    v_date DATE;
    v_etat TEXT;
BEGIN
    IF TG_OP <> 'INSERT' THEN
        RAISE EXCEPTION 'ent_exa_ccf_evaluateur : ajout seulement' USING ERRCODE = '23514';
    END IF;
    SELECT discipline, prevue_le::date, etat INTO v_disc, v_date, v_etat FROM public.ent_exa_ccf_situation WHERE etablissement_id = NEW.etablissement_id AND id = NEW.situation_id;
    IF v_etat IS DISTINCT FROM 'prevue' THEN
        RAISE EXCEPTION 'ent_exa_ccf_evaluateur : situation absente ou PV arrêté' USING ERRCODE = '23514';
    END IF;
    IF NOT EXISTS (SELECT 1 FROM public.ent_exa_ccf_habilitation h WHERE h.etablissement_id = NEW.etablissement_id AND h.user_id = NEW.user_id AND h.discipline = v_disc
                      AND h.valide_du <= v_date AND (h.valide_au IS NULL OR h.valide_au >= v_date)) THEN
        RAISE EXCEPTION 'ent_exa_ccf_evaluateur : évaluateur non habilité au CCF pour cette discipline' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_ccf_evaluateur_garde_trg ON public.ent_exa_ccf_evaluateur;
CREATE TRIGGER ent_exa_ccf_evaluateur_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_ccf_evaluateur
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_ccf_evaluateur_garde();

CREATE OR REPLACE FUNCTION public.ent_exa_ccf_critere_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_etat TEXT;
BEGIN
    IF TG_OP <> 'INSERT' THEN
        RAISE EXCEPTION 'ent_exa_ccf_critere : la grille s''établit avant les évaluations, ajout seulement' USING ERRCODE = '23514';
    END IF;
    SELECT etat INTO v_etat FROM public.ent_exa_ccf_situation WHERE etablissement_id = NEW.etablissement_id AND id = NEW.situation_id;
    IF v_etat IS DISTINCT FROM 'prevue' OR EXISTS (SELECT 1 FROM public.ent_exa_ccf_evaluation e WHERE e.etablissement_id = NEW.etablissement_id AND e.situation_id = NEW.situation_id) THEN
        RAISE EXCEPTION 'ent_exa_ccf_critere : la grille ne change plus (évaluations commencées ou PV arrêté)' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_ccf_critere_garde_trg ON public.ent_exa_ccf_critere;
CREATE TRIGGER ent_exa_ccf_critere_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_ccf_critere
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_ccf_critere_garde();

-- Évaluation : candidat inscrit à l'épreuve de la situation, situation sans PV arrêté, lignée posée par la situation.
CREATE OR REPLACE FUNCTION public.ent_exa_ccf_evaluation_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_etat TEXT;
    v_lignee UUID;
    v_epreuve UUID;
    v_ok BOOLEAN;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_exa_ccf_evaluation : une évaluation ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    SELECT etat, lignee_id, epreuve_id INTO v_etat, v_lignee, v_epreuve FROM public.ent_exa_ccf_situation WHERE etablissement_id = NEW.etablissement_id AND id = NEW.situation_id;
    IF v_etat IS DISTINCT FROM 'prevue' THEN
        RAISE EXCEPTION 'ent_exa_ccf_evaluation : situation absente ou PV arrêté' USING ERRCODE = '23514';
    END IF;
    IF NEW.lignee_id <> v_lignee THEN
        RAISE EXCEPTION 'ent_exa_ccf_evaluation : lignée incohérente' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'INSERT' THEN
        SELECT EXISTS (SELECT 1 FROM public.ent_exa_candidat c WHERE c.etablissement_id = NEW.etablissement_id AND c.id = NEW.candidat_id
                          AND c.epreuve_id = v_epreuve AND c.statut = 'inscrit' AND c.retire_le IS NULL) INTO v_ok;
        IF NOT v_ok THEN
            RAISE EXCEPTION 'ent_exa_ccf_evaluation : candidat non inscrit à l''épreuve de cette situation' USING ERRCODE = '23514';
        END IF;
    ELSIF NEW.situation_id IS DISTINCT FROM OLD.situation_id OR NEW.candidat_id IS DISTINCT FROM OLD.candidat_id OR NEW.lignee_id IS DISTINCT FROM OLD.lignee_id THEN
        RAISE EXCEPTION 'ent_exa_ccf_evaluation : situation et candidat ne changent pas' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_ccf_evaluation_garde_trg ON public.ent_exa_ccf_evaluation;
CREATE TRIGGER ent_exa_ccf_evaluation_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_ccf_evaluation
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_ccf_evaluation_garde();

-- Points par critère : corrigeables tant que le PV n'est pas arrêté (la ligne d'évaluation reste, ses points se réécrivent).
CREATE OR REPLACE FUNCTION public.ent_exa_ccf_evaluation_critere_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_etat TEXT;
    v_eval UUID := COALESCE(NEW.evaluation_id, OLD.evaluation_id);
    v_etab UUID := COALESCE(NEW.etablissement_id, OLD.etablissement_id);
BEGIN
    SELECT s.etat INTO v_etat FROM public.ent_exa_ccf_evaluation e JOIN public.ent_exa_ccf_situation s ON s.etablissement_id = e.etablissement_id AND s.id = e.situation_id
     WHERE e.etablissement_id = v_etab AND e.id = v_eval;
    IF v_etat IS DISTINCT FROM 'prevue' THEN
        RAISE EXCEPTION 'ent_exa_ccf_evaluation_critere : PV arrêté, les points ne changent plus' USING ERRCODE = '23514';
    END IF;
    RETURN COALESCE(NEW, OLD);
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_ccf_evaluation_critere_garde_trg ON public.ent_exa_ccf_evaluation_critere;
CREATE TRIGGER ent_exa_ccf_evaluation_critere_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_ccf_evaluation_critere
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_ccf_evaluation_critere_garde();
CREATE OR REPLACE FUNCTION public.ent_exa_ccf_signature_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP <> 'INSERT' THEN
        RAISE EXCEPTION 'ent_exa_ccf_pv_signature : ajout seulement' USING ERRCODE = '23514';
    END IF;
    IF NOT EXISTS (SELECT 1 FROM public.ent_exa_ccf_situation WHERE etablissement_id = NEW.etablissement_id AND id = NEW.situation_id AND etat = 'pv_arrete')
       OR NOT EXISTS (SELECT 1 FROM public.ent_exa_ccf_evaluateur WHERE etablissement_id = NEW.etablissement_id AND situation_id = NEW.situation_id AND user_id = NEW.user_id) THEN
        RAISE EXCEPTION 'ent_exa_ccf_pv_signature : PV non arrêté, ou signataire non évaluateur de la situation' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_ccf_pv_signature_garde_trg ON public.ent_exa_ccf_pv_signature;
CREATE TRIGGER ent_exa_ccf_pv_signature_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_ccf_pv_signature
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_ccf_signature_garde();

SELECT public.ent_rls_poser(ARRAY['ent_exa_ccf_habilitation', 'ent_exa_ccf_situation', 'ent_exa_ccf_evaluateur', 'ent_exa_ccf_critere',
                                  'ent_exa_ccf_evaluation', 'ent_exa_ccf_evaluation_critere', 'ent_exa_ccf_pv_signature']);
