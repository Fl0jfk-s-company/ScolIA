-- 2769 — Socle 38 examens, lot EX10 « oraux » : oral du DNB, grand oral blanc, oraux blancs (`38_EXAMENS.md` §12.1, §12.2 ; EXA-280 à 289, R-EX21, R-EX27).
--
-- 1. `ent_exa_oral_jury` et `ent_exa_oral_jury_membre` : jurys d'une épreuve orale (deux membres au moins pour recevoir un passage).
-- 2. `ent_exa_oral_sujet` : sujet ou projet déclaré par le candidat (éventuellement en groupe), validé ou refusé par l'équipe.
-- 3. `ent_exa_oral_question` : questions déposées par le candidat (grand oral blanc) ; une question tirée ne se rejoue pas.
-- 4. `ent_exa_oral_passage` : un passage (candidat, jury, créneau). Jamais deux passages qui se chevauchent pour un même jury ou un même
--    candidat. Absent : un passage de rattrapage s'ajoute, l'absent reste en trace. Verrou de notation posé par la gestion.
-- 5. `ent_exa_oral_note` (+ `_critere`) : notes **ajoutées seulement**, une version par saisie ; après le verrou, une correction est
--    une nouvelle version motivée par la gestion. **L'IA ne note jamais** : aucune colonne ni route d'IA ici (R-EX27).
-- Additive et rejouable ; fonctions à `search_path` fixé ; RLS par `ent_rls_poser` ; aucune colonne JSON.

CREATE TABLE IF NOT EXISTS public.ent_exa_oral_jury (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    epreuve_id UUID NOT NULL,
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_oral_jury_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_oral_jury_lib_uq UNIQUE (etablissement_id, epreuve_id, libelle),
    CONSTRAINT ent_exa_oral_jury_epreuve_fk FOREIGN KEY (etablissement_id, epreuve_id)
        REFERENCES public.ent_exa_epreuve (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_exa_oral_jury_membre (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    jury_id UUID NOT NULL,
    user_id UUID NOT NULL,
    ajoute_par UUID NOT NULL,
    ajoute_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_oral_jury_membre_uq UNIQUE (etablissement_id, jury_id, user_id),
    CONSTRAINT ent_exa_oral_jury_membre_fk FOREIGN KEY (etablissement_id, jury_id)
        REFERENCES public.ent_exa_oral_jury (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_exa_oral_sujet (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    epreuve_id UUID NOT NULL,
    candidat_id UUID NOT NULL,
    intitule TEXT NOT NULL CHECK (char_length(btrim(intitule)) BETWEEN 1 AND 300),
    groupe_ref UUID,
    etat TEXT NOT NULL DEFAULT 'declare' CHECK (etat IN ('declare', 'valide', 'refuse')),
    declare_par UUID NOT NULL,
    declare_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    decide_par UUID,
    decide_le TIMESTAMPTZ,
    motif TEXT CHECK (motif IS NULL OR char_length(btrim(motif)) BETWEEN 1 AND 300),
    CONSTRAINT ent_exa_oral_sujet_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_oral_sujet_decision_chk CHECK ((etat = 'declare') = (decide_le IS NULL) AND (decide_le IS NULL) = (decide_par IS NULL)),
    CONSTRAINT ent_exa_oral_sujet_candidat_fk FOREIGN KEY (etablissement_id, candidat_id)
        REFERENCES public.ent_exa_candidat (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_oral_sujet_epreuve_fk FOREIGN KEY (etablissement_id, epreuve_id)
        REFERENCES public.ent_exa_epreuve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_exa_oral_sujet_actif_uq ON public.ent_exa_oral_sujet (etablissement_id, candidat_id) WHERE etat <> 'refuse';

CREATE TABLE IF NOT EXISTS public.ent_exa_oral_question (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    epreuve_id UUID NOT NULL,
    candidat_id UUID NOT NULL,
    texte TEXT NOT NULL CHECK (char_length(btrim(texte)) BETWEEN 1 AND 500),
    depose_par UUID NOT NULL,
    depose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    tire_le TIMESTAMPTZ,
    CONSTRAINT ent_exa_oral_question_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_oral_question_candidat_fk FOREIGN KEY (etablissement_id, candidat_id)
        REFERENCES public.ent_exa_candidat (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_exa_oral_passage (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    epreuve_id UUID NOT NULL,
    candidat_id UUID NOT NULL,
    jury_id UUID NOT NULL,
    salle_epreuve_id UUID,
    debut TIMESTAMPTZ NOT NULL,
    fin TIMESTAMPTZ NOT NULL,
    etat TEXT NOT NULL DEFAULT 'planifie' CHECK (etat IN ('planifie', 'passe', 'absent')),
    rattrape_de UUID,
    question_tiree_id UUID,
    verrou_par UUID,
    verrou_le TIMESTAMPTZ,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_oral_passage_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_oral_passage_fin_chk CHECK (fin > debut AND fin - debut <= interval '2 hours'),
    CONSTRAINT ent_exa_oral_passage_verrou_chk CHECK ((verrou_le IS NULL) = (verrou_par IS NULL) AND (verrou_le IS NULL OR etat = 'passe')),
    CONSTRAINT ent_exa_oral_passage_candidat_fk FOREIGN KEY (etablissement_id, candidat_id)
        REFERENCES public.ent_exa_candidat (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_oral_passage_jury_fk FOREIGN KEY (etablissement_id, jury_id)
        REFERENCES public.ent_exa_oral_jury (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_oral_passage_salle_fk FOREIGN KEY (etablissement_id, salle_epreuve_id)
        REFERENCES public.ent_exa_salle (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_oral_passage_rattrape_fk FOREIGN KEY (etablissement_id, rattrape_de)
        REFERENCES public.ent_exa_oral_passage (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_oral_passage_question_fk FOREIGN KEY (etablissement_id, question_tiree_id)
        REFERENCES public.ent_exa_oral_question (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_exa_oral_passage_question_uq ON public.ent_exa_oral_passage (etablissement_id, question_tiree_id) WHERE question_tiree_id IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS ent_exa_oral_passage_actif_uq ON public.ent_exa_oral_passage (etablissement_id, epreuve_id, candidat_id) WHERE etat <> 'absent';

CREATE TABLE IF NOT EXISTS public.ent_exa_oral_note (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    passage_id UUID NOT NULL,
    version INTEGER NOT NULL CHECK (version >= 1),
    note NUMERIC(4, 2) NOT NULL CHECK (note BETWEEN 0 AND 20),
    appreciation TEXT CHECK (appreciation IS NULL OR char_length(btrim(appreciation)) BETWEEN 1 AND 600),
    saisi_par UUID NOT NULL,
    saisi_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    motif_correction TEXT CHECK (motif_correction IS NULL OR char_length(btrim(motif_correction)) BETWEEN 1 AND 300),
    CONSTRAINT ent_exa_oral_note_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_oral_note_version_uq UNIQUE (etablissement_id, passage_id, version),
    CONSTRAINT ent_exa_oral_note_passage_fk FOREIGN KEY (etablissement_id, passage_id)
        REFERENCES public.ent_exa_oral_passage (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_exa_oral_note_critere (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    note_id UUID NOT NULL,
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120),
    points NUMERIC(5, 2) NOT NULL CHECK (points >= 0),
    maximum NUMERIC(5, 2) NOT NULL CHECK (maximum > 0),
    CONSTRAINT ent_exa_oral_note_critere_chk CHECK (points <= maximum),
    CONSTRAINT ent_exa_oral_note_critere_fk FOREIGN KEY (etablissement_id, note_id)
        REFERENCES public.ent_exa_oral_note (etablissement_id, id) ON DELETE RESTRICT
);

-- Jury : membres ajoutés ou retirés tant qu'aucun passage ne s'y appuie n'est pas contrôlé ici (la gestion décide) ; épreuve orale seulement.
CREATE OR REPLACE FUNCTION public.ent_exa_oral_jury_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_nature TEXT;
BEGIN
    IF TG_OP <> 'INSERT' THEN
        RAISE EXCEPTION 'ent_exa_oral_jury : un jury ne se modifie ni ne se supprime' USING ERRCODE = '23514';
    END IF;
    SELECT nature INTO v_nature FROM public.ent_exa_epreuve WHERE etablissement_id = NEW.etablissement_id AND id = NEW.epreuve_id;
    IF v_nature IS DISTINCT FROM 'oral' THEN
        RAISE EXCEPTION 'ent_exa_oral_jury : l''épreuve n''est pas un oral' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_oral_jury_garde_trg ON public.ent_exa_oral_jury;
CREATE TRIGGER ent_exa_oral_jury_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_oral_jury
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_oral_jury_garde();

-- Passage : candidat de l'épreuve, jury de l'épreuve avec au moins deux membres, pas de chevauchement (jury, candidat), faits figés,
-- état qui n'avance que de « planifié » vers « passé » ou « absent », verrou posé une fois, question tirée une fois.
CREATE OR REPLACE FUNCTION public.ent_exa_oral_passage_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_ok BOOLEAN;
    v_membres INTEGER;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_exa_oral_passage : un passage ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'INSERT' THEN
        SELECT EXISTS (SELECT 1 FROM public.ent_exa_candidat c JOIN public.ent_exa_epreuve e ON e.etablissement_id = c.etablissement_id AND e.id = c.epreuve_id
                        WHERE c.etablissement_id = NEW.etablissement_id AND c.id = NEW.candidat_id AND c.epreuve_id = NEW.epreuve_id
                          AND c.statut = 'inscrit' AND c.retire_le IS NULL AND e.etat = 'prevue' AND e.nature = 'oral') INTO v_ok;
        IF NOT v_ok THEN
            RAISE EXCEPTION 'ent_exa_oral_passage : candidat non inscrit à cet oral, ou épreuve annulée' USING ERRCODE = '23514';
        END IF;
        SELECT count(*) INTO v_membres FROM public.ent_exa_oral_jury_membre m JOIN public.ent_exa_oral_jury j ON j.etablissement_id = m.etablissement_id AND j.id = m.jury_id
         WHERE m.etablissement_id = NEW.etablissement_id AND m.jury_id = NEW.jury_id AND j.epreuve_id = NEW.epreuve_id;
        IF v_membres < 2 THEN
            RAISE EXCEPTION 'ent_exa_oral_passage : un jury compte deux membres au moins' USING ERRCODE = '23514';
        END IF;
        IF NEW.etat <> 'planifie' OR NEW.verrou_le IS NOT NULL OR NEW.question_tiree_id IS NOT NULL THEN
            RAISE EXCEPTION 'ent_exa_oral_passage : un passage naît planifié' USING ERRCODE = '23514';
        END IF;
    ELSE
        IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.epreuve_id IS DISTINCT FROM OLD.epreuve_id
           OR NEW.candidat_id IS DISTINCT FROM OLD.candidat_id OR NEW.rattrape_de IS DISTINCT FROM OLD.rattrape_de OR NEW.cree_par IS DISTINCT FROM OLD.cree_par THEN
            RAISE EXCEPTION 'ent_exa_oral_passage : candidat et épreuve d''un passage ne changent pas' USING ERRCODE = '23514';
        END IF;
        IF OLD.verrou_le IS NOT NULL THEN
            RAISE EXCEPTION 'ent_exa_oral_passage : passage verrouillé' USING ERRCODE = '23514';
        END IF;
        IF OLD.etat <> 'planifie' AND (NEW.etat IS DISTINCT FROM OLD.etat OR NEW.jury_id IS DISTINCT FROM OLD.jury_id OR NEW.debut IS DISTINCT FROM OLD.debut OR NEW.fin IS DISTINCT FROM OLD.fin) THEN
            RAISE EXCEPTION 'ent_exa_oral_passage : un passage tenu ou absent ne se déplace plus' USING ERRCODE = '23514';
        END IF;
        IF OLD.question_tiree_id IS NOT NULL AND NEW.question_tiree_id IS DISTINCT FROM OLD.question_tiree_id THEN
            RAISE EXCEPTION 'ent_exa_oral_passage : la question tirée ne se rejoue pas' USING ERRCODE = '23514';
        END IF;
        IF NEW.etat <> OLD.etat AND OLD.etat <> 'planifie' THEN
            RAISE EXCEPTION 'ent_exa_oral_passage : transition impossible' USING ERRCODE = '23514';
        END IF;
        IF NEW.jury_id IS DISTINCT FROM OLD.jury_id THEN
            SELECT count(*) INTO v_membres FROM public.ent_exa_oral_jury_membre m JOIN public.ent_exa_oral_jury j ON j.etablissement_id = m.etablissement_id AND j.id = m.jury_id
             WHERE m.etablissement_id = NEW.etablissement_id AND m.jury_id = NEW.jury_id AND j.epreuve_id = NEW.epreuve_id;
            IF v_membres < 2 THEN
                RAISE EXCEPTION 'ent_exa_oral_passage : un jury compte deux membres au moins' USING ERRCODE = '23514';
            END IF;
        END IF;
    END IF;
    IF NEW.etat <> 'absent' AND (TG_OP = 'INSERT' OR NEW.jury_id IS DISTINCT FROM OLD.jury_id OR NEW.debut IS DISTINCT FROM OLD.debut OR NEW.fin IS DISTINCT FROM OLD.fin OR NEW.etat IS DISTINCT FROM OLD.etat) THEN
        SELECT EXISTS (SELECT 1 FROM public.ent_exa_oral_passage p
                        WHERE p.etablissement_id = NEW.etablissement_id AND p.id <> NEW.id AND p.etat <> 'absent'
                          AND (p.jury_id = NEW.jury_id OR p.candidat_id = NEW.candidat_id OR (NEW.salle_epreuve_id IS NOT NULL AND p.salle_epreuve_id = NEW.salle_epreuve_id))
                          AND p.debut < NEW.fin AND NEW.debut < p.fin) INTO v_ok;
        IF v_ok THEN
            RAISE EXCEPTION 'ent_exa_oral_passage : chevauchement (jury, candidat ou salle déjà pris sur ce créneau)' USING ERRCODE = '23514';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_oral_passage_garde_trg ON public.ent_exa_oral_passage;
CREATE TRIGGER ent_exa_oral_passage_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_oral_passage
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_oral_passage_garde();

-- Notes : ajoutées seulement, sur un passage tenu ; une version consécutive ; après le verrou, la version porte un motif de correction.
CREATE OR REPLACE FUNCTION public.ent_exa_oral_note_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_etat TEXT;
    v_verrou TIMESTAMPTZ;
    v_max INTEGER;
BEGIN
    IF TG_OP <> 'INSERT' THEN
        RAISE EXCEPTION '% : les notes s''ajoutent seulement (correction par version)', TG_TABLE_NAME USING ERRCODE = '23514';
    END IF;
    SELECT etat, verrou_le INTO v_etat, v_verrou FROM public.ent_exa_oral_passage WHERE etablissement_id = NEW.etablissement_id AND id = NEW.passage_id FOR SHARE;
    IF v_etat IS DISTINCT FROM 'passe' THEN
        RAISE EXCEPTION 'ent_exa_oral_note : le passage n''est pas tenu' USING ERRCODE = '23514';
    END IF;
    SELECT COALESCE(max(version), 0) INTO v_max FROM public.ent_exa_oral_note WHERE etablissement_id = NEW.etablissement_id AND passage_id = NEW.passage_id;
    IF NEW.version <> v_max + 1 THEN
        RAISE EXCEPTION 'ent_exa_oral_note : version non consécutive' USING ERRCODE = '23514';
    END IF;
    IF v_verrou IS NOT NULL AND NEW.motif_correction IS NULL THEN
        RAISE EXCEPTION 'ent_exa_oral_note : passage verrouillé, une correction porte un motif' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_oral_note_garde_trg ON public.ent_exa_oral_note;
CREATE TRIGGER ent_exa_oral_note_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_oral_note
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_oral_note_garde();
CREATE OR REPLACE FUNCTION public.ent_exa_oral_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP <> 'INSERT' THEN
        RAISE EXCEPTION '% : ajout seulement', TG_TABLE_NAME USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_oral_note_critere_garde_trg ON public.ent_exa_oral_note_critere;
CREATE TRIGGER ent_exa_oral_note_critere_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_oral_note_critere
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_oral_ajout_seul();
DROP TRIGGER IF EXISTS ent_exa_oral_jury_membre_garde_trg ON public.ent_exa_oral_jury_membre;
CREATE TRIGGER ent_exa_oral_jury_membre_garde_trg BEFORE UPDATE ON public.ent_exa_oral_jury_membre
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_oral_ajout_seul();

-- Question : seul le tirage s'écrit, une fois ; jamais supprimée.
CREATE OR REPLACE FUNCTION public.ent_exa_oral_question_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_exa_oral_question : une question ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'UPDATE' AND (NEW.texte IS DISTINCT FROM OLD.texte OR NEW.candidat_id IS DISTINCT FROM OLD.candidat_id OR NEW.epreuve_id IS DISTINCT FROM OLD.epreuve_id
                             OR NEW.depose_le IS DISTINCT FROM OLD.depose_le OR (OLD.tire_le IS NOT NULL AND NEW.tire_le IS DISTINCT FROM OLD.tire_le)) THEN
        RAISE EXCEPTION 'ent_exa_oral_question : le texte ne change pas et le tirage ne se rejoue pas' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_oral_question_garde_trg ON public.ent_exa_oral_question;
CREATE TRIGGER ent_exa_oral_question_garde_trg BEFORE UPDATE OR DELETE ON public.ent_exa_oral_question
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_oral_question_garde();

SELECT public.ent_rls_poser(ARRAY['ent_exa_oral_jury', 'ent_exa_oral_jury_membre', 'ent_exa_oral_sujet', 'ent_exa_oral_question',
                                  'ent_exa_oral_passage', 'ent_exa_oral_note', 'ent_exa_oral_note_critere']);
