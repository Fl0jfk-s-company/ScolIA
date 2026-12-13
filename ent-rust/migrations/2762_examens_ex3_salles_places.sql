-- 2762 — Socle 38 examens, lot EX3 « salles d'épreuve, placement, voisins séparés » (`38_EXAMENS.md` §8, §20.3 ; EXA-140 à 148, R-EX8).
--
-- 1. `ent_exa_salle` : une salle (socle 5) mobilisée pour une épreuve, avec sa capacité d'examen (S38-01 : la moitié de la
--    capacité ordinaire par défaut), son responsable et l'heure de fin de salle. Une salle « à part » n'est jamais remplie
--    automatiquement (elle sert aux mesures, lot EX5).
-- 2. `ent_exa_place` : un candidat dans une salle, à une table ; un candidat n'a qu'une place (R-EX8) ; une place verrouillée
--    n'est pas recalculée.
-- 3. `ent_exa_voisin_separe` : deux élèves à ne pas placer côte à côte, pour une session.
-- Gardes : place et salle ne s'écrivent que sur une épreuve prévue ; le candidat et la salle sont de la même épreuve ; un
-- candidat retiré perd sa place. Additive et rejouable ; fonctions à `search_path` fixé ; RLS par `ent_rls_poser`.

CREATE TABLE IF NOT EXISTS public.ent_exa_salle (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    epreuve_id UUID NOT NULL,
    salle_id UUID NOT NULL,
    capacite_utile SMALLINT NOT NULL CHECK (capacite_utile BETWEEN 1 AND 500),
    a_part BOOLEAN NOT NULL DEFAULT false,
    responsable_user_id UUID,
    fin_prevue TIMESTAMPTZ NOT NULL,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_salle_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_salle_epreuve_salle_uq UNIQUE (etablissement_id, epreuve_id, salle_id),
    CONSTRAINT ent_exa_salle_epreuve_fk FOREIGN KEY (etablissement_id, epreuve_id)
        REFERENCES public.ent_exa_epreuve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_salle_salle_fk FOREIGN KEY (salle_id, etablissement_id)
        REFERENCES public.ent_salle (id, etablissement_id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_exa_place (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    candidat_id UUID NOT NULL,
    salle_epreuve_id UUID NOT NULL,
    numero_table SMALLINT NOT NULL CHECK (numero_table BETWEEN 1 AND 500),
    verrouillee BOOLEAN NOT NULL DEFAULT false,
    place_par UUID NOT NULL,
    place_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_place_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_place_candidat_uq UNIQUE (etablissement_id, candidat_id),
    CONSTRAINT ent_exa_place_table_uq UNIQUE (etablissement_id, salle_epreuve_id, numero_table),
    CONSTRAINT ent_exa_place_candidat_fk FOREIGN KEY (etablissement_id, candidat_id)
        REFERENCES public.ent_exa_candidat (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_place_salle_fk FOREIGN KEY (etablissement_id, salle_epreuve_id)
        REFERENCES public.ent_exa_salle (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_exa_voisin_separe (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    session_id UUID NOT NULL,
    eleve_a_id UUID NOT NULL,
    eleve_b_id UUID NOT NULL,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_voisin_separe_uq UNIQUE (etablissement_id, session_id, eleve_a_id, eleve_b_id),
    CONSTRAINT ent_exa_voisin_separe_ordre_chk CHECK (eleve_a_id < eleve_b_id),
    CONSTRAINT ent_exa_voisin_separe_session_fk FOREIGN KEY (etablissement_id, session_id)
        REFERENCES public.ent_exa_session (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_voisin_separe_a_fk FOREIGN KEY (etablissement_id, eleve_a_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_voisin_separe_b_fk FOREIGN KEY (etablissement_id, eleve_b_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);

-- Garde des salles d'épreuve : sur une épreuve prévue ; seuls le responsable et la capacité utile se modifient ; une salle
-- qui porte des places ne se retire pas.
CREATE OR REPLACE FUNCTION public.ent_exa_salle_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_etat TEXT;
BEGIN
    SELECT e.etat INTO v_etat FROM public.ent_exa_epreuve e
     WHERE e.etablissement_id = COALESCE(NEW.etablissement_id, OLD.etablissement_id)
       AND e.id = COALESCE(NEW.epreuve_id, OLD.epreuve_id);
    IF v_etat IS DISTINCT FROM 'prevue' THEN
        RAISE EXCEPTION 'ent_exa_salle : l''épreuve n''est plus prévue' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'UPDATE' AND (NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.epreuve_id IS DISTINCT FROM OLD.epreuve_id OR NEW.salle_id IS DISTINCT FROM OLD.salle_id
       OR NEW.cree_par IS DISTINCT FROM OLD.cree_par OR NEW.cree_le IS DISTINCT FROM OLD.cree_le) THEN
        RAISE EXCEPTION 'ent_exa_salle : seuls la capacité, le type, le responsable et l''heure de fin se modifient' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'UPDATE' AND NEW.capacite_utile < OLD.capacite_utile AND
       (SELECT count(*) FROM public.ent_exa_place p WHERE p.etablissement_id = NEW.etablissement_id AND p.salle_epreuve_id = NEW.id) > NEW.capacite_utile THEN
        RAISE EXCEPTION 'ent_exa_salle : la capacité ne peut pas passer sous le nombre de places occupées' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'DELETE' AND EXISTS (SELECT 1 FROM public.ent_exa_place p WHERE p.etablissement_id = OLD.etablissement_id AND p.salle_epreuve_id = OLD.id) THEN
        RAISE EXCEPTION 'ent_exa_salle : une salle qui porte des places ne se retire pas' USING ERRCODE = '23514';
    END IF;
    RETURN COALESCE(NEW, OLD);
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_salle_garde_trg ON public.ent_exa_salle;
CREATE TRIGGER ent_exa_salle_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_salle
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_salle_garde();

-- Garde des places : candidat vivant et inscrit, salle de la même épreuve, capacité tenue, épreuve prévue.
CREATE OR REPLACE FUNCTION public.ent_exa_place_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_epreuve_c UUID;
    v_epreuve_s UUID;
    v_capacite SMALLINT;
    v_retire TIMESTAMPTZ;
    v_statut TEXT;
    v_etat TEXT;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    IF TG_OP = 'UPDATE' AND (NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
                             OR NEW.candidat_id IS DISTINCT FROM OLD.candidat_id) THEN
        RAISE EXCEPTION 'ent_exa_place : le candidat d''une place ne change pas' USING ERRCODE = '23514';
    END IF;
    SELECT c.epreuve_id, c.retire_le, c.statut INTO v_epreuve_c, v_retire, v_statut FROM public.ent_exa_candidat c
     WHERE c.etablissement_id = NEW.etablissement_id AND c.id = NEW.candidat_id;
    SELECT s.epreuve_id, s.capacite_utile INTO v_epreuve_s, v_capacite FROM public.ent_exa_salle s
     WHERE s.etablissement_id = NEW.etablissement_id AND s.id = NEW.salle_epreuve_id;
    IF v_epreuve_c IS DISTINCT FROM v_epreuve_s THEN
        RAISE EXCEPTION 'ent_exa_place : le candidat et la salle ne sont pas de la même épreuve' USING ERRCODE = '23514';
    END IF;
    IF v_retire IS NOT NULL OR v_statut <> 'inscrit' THEN
        RAISE EXCEPTION 'ent_exa_place : seul un candidat inscrit se place' USING ERRCODE = '23514';
    END IF;
    SELECT e.etat INTO v_etat FROM public.ent_exa_epreuve e WHERE e.etablissement_id = NEW.etablissement_id AND e.id = v_epreuve_c;
    IF v_etat IS DISTINCT FROM 'prevue' THEN
        RAISE EXCEPTION 'ent_exa_place : l''épreuve n''est plus prévue' USING ERRCODE = '23514';
    END IF;
    IF (SELECT count(*) FROM public.ent_exa_place p WHERE p.etablissement_id = NEW.etablissement_id
           AND p.salle_epreuve_id = NEW.salle_epreuve_id AND p.id <> NEW.id) >= v_capacite THEN
        RAISE EXCEPTION 'ent_exa_place : la salle est pleine' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_place_garde_trg ON public.ent_exa_place;
CREATE TRIGGER ent_exa_place_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_place
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_place_garde();

-- Un candidat retiré ou exempté perd sa place (la table se libère).
CREATE OR REPLACE FUNCTION public.ent_exa_candidat_place_liberee() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF NEW.retire_le IS NOT NULL OR NEW.statut <> 'inscrit' THEN
        DELETE FROM public.ent_exa_place WHERE etablissement_id = NEW.etablissement_id AND candidat_id = NEW.id;
    END IF;
    RETURN NULL;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_candidat_place_liberee_trg ON public.ent_exa_candidat;
CREATE TRIGGER ent_exa_candidat_place_liberee_trg AFTER UPDATE ON public.ent_exa_candidat
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_candidat_place_liberee();

SELECT public.ent_rls_poser(ARRAY['ent_exa_salle', 'ent_exa_place', 'ent_exa_voisin_separe']);
