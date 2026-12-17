-- 2764 — Socle 38 examens, lot EX5 « aménagements d'examen : décisions, mesures, application » (`38_EXAMENS.md` §10 ; R-EX9, R-EX11 à R-EX13).
--
-- 1. `ent_exa_amenagement_decision` : la **décision** de l'autorité pour un élève (examen, autorité, date, validité, recours).
--    Aucune pièce médicale ni diagnostic (R-EX11) : des codes du référentiel de mesures, jamais de texte libre médical.
-- 2. `ent_exa_amenagement_mesure` : les mesures accordées ou refusées par la décision ; une majoration de temps ne dépasse
--    pas un tiers (R-EX9), gardée en base.
-- 3. `ent_exa_mesure_application` : ce que le plan applique à un candidat (mesure, valeur, source) ; recalculable tant que
--    l'épreuve est prévue.
-- Additive et rejouable ; fonctions à `search_path` fixé ; RLS par `ent_rls_poser` ; aucune colonne JSON.

CREATE TABLE IF NOT EXISTS public.ent_exa_amenagement_decision (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    examen_code TEXT NOT NULL CHECK (examen_code ~ '^[a-z][a-z0-9_]{1,39}$'),
    session_libelle TEXT CHECK (session_libelle IS NULL OR char_length(btrim(session_libelle)) BETWEEN 1 AND 120),
    autorite TEXT NOT NULL CHECK (char_length(btrim(autorite)) BETWEEN 1 AND 200),
    decide_le DATE NOT NULL,
    valable_jusqu_au DATE,
    recours_depose_le DATE,
    recours_issue TEXT CHECK (recours_issue IS NULL OR recours_issue IN ('maintenue', 'modifiee', 'annulee')),
    saisie_par UUID NOT NULL,
    saisie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    remplacee_par UUID,
    CONSTRAINT ent_exa_decision_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_decision_dates_chk CHECK (valable_jusqu_au IS NULL OR valable_jusqu_au >= decide_le),
    CONSTRAINT ent_exa_decision_recours_chk CHECK (recours_issue IS NULL OR recours_depose_le IS NOT NULL),
    CONSTRAINT ent_exa_decision_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_decision_remplacee_fk FOREIGN KEY (etablissement_id, remplacee_par)
        REFERENCES public.ent_exa_amenagement_decision (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_exa_decision_eleve_idx ON public.ent_exa_amenagement_decision (etablissement_id, eleve_id, decide_le DESC);

CREATE TABLE IF NOT EXISTS public.ent_exa_amenagement_mesure (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    decision_id UUID NOT NULL,
    mesure_ref_id UUID NOT NULL,
    valeur NUMERIC(6, 4) CHECK (valeur IS NULL OR valeur > 0),
    statut TEXT NOT NULL CHECK (statut IN ('accordee', 'refusee')),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_mesure_decision_uq UNIQUE (etablissement_id, decision_id, mesure_ref_id),
    CONSTRAINT ent_exa_mesure_decision_fk FOREIGN KEY (etablissement_id, decision_id)
        REFERENCES public.ent_exa_amenagement_decision (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_mesure_ref_fk FOREIGN KEY (etablissement_id, mesure_ref_id)
        REFERENCES public.ent_exa_mesure_ref (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_exa_mesure_application (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    candidat_id UUID NOT NULL,
    mesure_ref_id UUID NOT NULL,
    valeur NUMERIC(6, 4),
    source TEXT NOT NULL CHECK (source IN ('decision', 'pap_pps')),
    calculee_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_application_uq UNIQUE (etablissement_id, candidat_id, mesure_ref_id),
    CONSTRAINT ent_exa_application_candidat_fk FOREIGN KEY (etablissement_id, candidat_id)
        REFERENCES public.ent_exa_candidat (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_application_ref_fk FOREIGN KEY (etablissement_id, mesure_ref_id)
        REFERENCES public.ent_exa_mesure_ref (etablissement_id, id) ON DELETE RESTRICT
);

-- Décision : le contenu est figé ; seuls le recours (une fois, et son issue) et le remplacement s'écrivent ; jamais supprimée.
CREATE OR REPLACE FUNCTION public.ent_exa_decision_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE'
       OR NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id OR NEW.examen_code IS DISTINCT FROM OLD.examen_code
       OR NEW.session_libelle IS DISTINCT FROM OLD.session_libelle OR NEW.autorite IS DISTINCT FROM OLD.autorite
       OR NEW.decide_le IS DISTINCT FROM OLD.decide_le OR NEW.valable_jusqu_au IS DISTINCT FROM OLD.valable_jusqu_au
       OR NEW.saisie_par IS DISTINCT FROM OLD.saisie_par OR NEW.saisie_le IS DISTINCT FROM OLD.saisie_le
       OR (OLD.recours_depose_le IS NOT NULL AND NEW.recours_depose_le IS DISTINCT FROM OLD.recours_depose_le)
       OR (OLD.recours_issue IS NOT NULL AND NEW.recours_issue IS DISTINCT FROM OLD.recours_issue)
       OR (OLD.remplacee_par IS NOT NULL AND NEW.remplacee_par IS DISTINCT FROM OLD.remplacee_par) THEN
        RAISE EXCEPTION 'ent_exa_amenagement_decision : la décision est figée (seuls le recours et le remplacement s''écrivent, une fois)' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_decision_garde_trg ON public.ent_exa_amenagement_decision;
CREATE TRIGGER ent_exa_decision_garde_trg BEFORE UPDATE OR DELETE ON public.ent_exa_amenagement_decision
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_decision_garde();

-- Mesure d'une décision : ajout seul ; majoration de temps obligatoire et au plus un tiers (R-EX9), absente des autres unités.
CREATE OR REPLACE FUNCTION public.ent_exa_decision_mesure_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_unite TEXT;
BEGIN
    IF TG_OP <> 'INSERT' THEN
        RAISE EXCEPTION 'ent_exa_amenagement_mesure : les mesures d''une décision ne se modifient ni ne se suppriment (nouvelle décision)' USING ERRCODE = '23514';
    END IF;
    SELECT m.parametre_unite INTO v_unite FROM public.ent_exa_mesure_ref m WHERE m.etablissement_id = NEW.etablissement_id AND m.id = NEW.mesure_ref_id;
    IF v_unite = 'fraction' AND NEW.statut = 'accordee' AND (NEW.valeur IS NULL OR NEW.valeur > 0.3334) THEN
        RAISE EXCEPTION 'ent_exa_amenagement_mesure : la majoration de temps est exigée et ne dépasse pas un tiers (R-EX9)' USING ERRCODE = '23514';
    END IF;
    IF v_unite = 'minutes' AND NEW.statut = 'accordee' AND (NEW.valeur IS NULL OR NEW.valeur > 240) THEN
        RAISE EXCEPTION 'ent_exa_amenagement_mesure : la durée de pause est exigée, 240 minutes au plus' USING ERRCODE = '23514';
    END IF;
    IF v_unite = 'aucun' AND NEW.valeur IS NOT NULL THEN
        RAISE EXCEPTION 'ent_exa_amenagement_mesure : cette mesure ne porte pas de valeur' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_decision_mesure_garde_trg ON public.ent_exa_amenagement_mesure;
CREATE TRIGGER ent_exa_decision_mesure_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_amenagement_mesure
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_decision_mesure_garde();

SELECT public.ent_rls_poser(ARRAY['ent_exa_amenagement_decision', 'ent_exa_amenagement_mesure', 'ent_exa_mesure_application']);
