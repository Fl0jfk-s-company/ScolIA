-- 2765 — Socle 38 examens, lot EX6 (allégé) « le jour de l'épreuve : émargement, absents, incidents » (`38_EXAMENS.md` §11.2, §11.5 ; EXA-221 à 227, R-EX18).
--
-- 1. `ent_exa_emargement` : le pointage d'un candidat (présent, retard, absent, abandon), l'heure d'arrivée, la sortie définitive
--    et la copie rendue. Un candidat n'a qu'un pointage ; il ne s'écrit que sur une épreuve prévue et pour un candidat inscrit.
-- 2. `ent_exa_incident` : un incident de salle ou d'épreuve (malaise, matériel, sujet erroné, alerte…), signalé puis clos.
--    Aucun diagnostic : le texte décrit les faits, jamais l'état de santé (R-EX11). La fraude est un lot à part (EX9).
-- Additive et rejouable ; fonctions à `search_path` fixé ; RLS par `ent_rls_poser` ; aucune colonne JSON.

CREATE TABLE IF NOT EXISTS public.ent_exa_emargement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    candidat_id UUID NOT NULL,
    statut TEXT NOT NULL CHECK (statut IN ('present', 'retard', 'absent', 'abandon')),
    arrive_le TIMESTAMPTZ,
    sortie_le TIMESTAMPTZ,
    copie_rendue BOOLEAN NOT NULL DEFAULT false,
    saisi_par UUID NOT NULL,
    saisi_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_emargement_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_emargement_candidat_uq UNIQUE (etablissement_id, candidat_id),
    CONSTRAINT ent_exa_emargement_absent_chk CHECK (statut <> 'absent' OR (arrive_le IS NULL AND sortie_le IS NULL AND NOT copie_rendue)),
    CONSTRAINT ent_exa_emargement_retard_chk CHECK (statut <> 'retard' OR arrive_le IS NOT NULL),
    CONSTRAINT ent_exa_emargement_abandon_chk CHECK (statut <> 'abandon' OR sortie_le IS NOT NULL),
    CONSTRAINT ent_exa_emargement_sortie_chk CHECK (sortie_le IS NULL OR arrive_le IS NULL OR sortie_le >= arrive_le),
    CONSTRAINT ent_exa_emargement_candidat_fk FOREIGN KEY (etablissement_id, candidat_id)
        REFERENCES public.ent_exa_candidat (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_exa_incident (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    epreuve_id UUID NOT NULL,
    salle_epreuve_id UUID,
    nature TEXT NOT NULL CHECK (nature IN ('malaise', 'sortie', 'materiel', 'sujet_errone', 'alerte', 'autre')),
    description TEXT NOT NULL CHECK (char_length(btrim(description)) BETWEEN 1 AND 600),
    signale_par UUID NOT NULL,
    signale_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    clos_par UUID,
    clos_le TIMESTAMPTZ,
    CONSTRAINT ent_exa_incident_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_incident_clos_chk CHECK ((clos_par IS NULL) = (clos_le IS NULL)),
    CONSTRAINT ent_exa_incident_epreuve_fk FOREIGN KEY (etablissement_id, epreuve_id)
        REFERENCES public.ent_exa_epreuve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_incident_salle_fk FOREIGN KEY (etablissement_id, salle_epreuve_id)
        REFERENCES public.ent_exa_salle (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_exa_incident_epreuve_idx ON public.ent_exa_incident (etablissement_id, epreuve_id, signale_le);

-- Pointage : sur une épreuve prévue, pour un candidat inscrit et non retiré ; jamais supprimé.
CREATE OR REPLACE FUNCTION public.ent_exa_emargement_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_etat TEXT;
    v_statut TEXT;
    v_retire TIMESTAMPTZ;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_exa_emargement : un pointage ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'UPDATE' AND (NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
                             OR NEW.candidat_id IS DISTINCT FROM OLD.candidat_id) THEN
        RAISE EXCEPTION 'ent_exa_emargement : le candidat d''un pointage ne change pas' USING ERRCODE = '23514';
    END IF;
    SELECT e.etat, c.statut, c.retire_le INTO v_etat, v_statut, v_retire
      FROM public.ent_exa_candidat c JOIN public.ent_exa_epreuve e ON e.etablissement_id = c.etablissement_id AND e.id = c.epreuve_id
     WHERE c.etablissement_id = NEW.etablissement_id AND c.id = NEW.candidat_id;
    IF v_etat IS DISTINCT FROM 'prevue' OR v_statut IS DISTINCT FROM 'inscrit' OR v_retire IS NOT NULL THEN
        RAISE EXCEPTION 'ent_exa_emargement : épreuve annulée, ou candidat exempté ou retiré' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_emargement_garde_trg ON public.ent_exa_emargement;
CREATE TRIGGER ent_exa_emargement_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_emargement
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_emargement_garde();

-- Incident : les faits signalés ne changent pas ; seule la clôture s'écrit, une fois ; jamais supprimé.
CREATE OR REPLACE FUNCTION public.ent_exa_incident_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_exa_incident : un incident ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'UPDATE' AND (NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
        OR NEW.epreuve_id IS DISTINCT FROM OLD.epreuve_id OR NEW.salle_epreuve_id IS DISTINCT FROM OLD.salle_epreuve_id
        OR NEW.nature IS DISTINCT FROM OLD.nature OR NEW.description IS DISTINCT FROM OLD.description
        OR NEW.signale_par IS DISTINCT FROM OLD.signale_par OR NEW.signale_le IS DISTINCT FROM OLD.signale_le
        OR (OLD.clos_le IS NOT NULL AND (NEW.clos_le IS DISTINCT FROM OLD.clos_le OR NEW.clos_par IS DISTINCT FROM OLD.clos_par))) THEN
        RAISE EXCEPTION 'ent_exa_incident : les faits signalés ne se modifient pas, la clôture s''écrit une fois' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_incident_garde_trg ON public.ent_exa_incident;
CREATE TRIGGER ent_exa_incident_garde_trg BEFORE UPDATE OR DELETE ON public.ent_exa_incident
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_incident_garde();

SELECT public.ent_rls_poser(ARRAY['ent_exa_emargement', 'ent_exa_incident']);
