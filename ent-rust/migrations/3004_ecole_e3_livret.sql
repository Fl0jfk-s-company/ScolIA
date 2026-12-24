-- 3004 — Socle 50 (premier degré), lot E50-3 : livret scolaire du premier degré.
-- Réf. : docs/socles/50_PREMIER_DEGRE.md §3 (E50-3). Additive et rejouable. Règle 38 : fin de tableau ; RLS par
-- `ent_rls_poser` ; fonctions avec `SET search_path`, relations qualifiées `public.` ; aucun JSON (D-036).

-- Positionnement d'un élève dans un domaine pour une période (quatre niveaux de maîtrise).
CREATE TABLE IF NOT EXISTS public.ent_ecole_livret_position (
    etablissement_id  UUID NOT NULL,
    annee_id          UUID NOT NULL,
    eleve_id          UUID NOT NULL,
    periode           TEXT NOT NULL,
    domaine           TEXT NOT NULL,
    maitrise          TEXT NOT NULL,
    saisi_par         UUID NOT NULL,
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, annee_id, eleve_id, periode, domaine),
    CONSTRAINT ent_ecole_lp_periode_chk CHECK (periode IN ('T1', 'T2', 'T3', 'S1', 'S2')),
    CONSTRAINT ent_ecole_lp_domaine_chk CHECK (domaine IN (
        'langage', 'francais', 'mathematiques', 'langues_vivantes', 'eps', 'arts', 'emc', 'sciences',
        'histoire_geographie', 'explorer_le_monde', 'numerique')),
    CONSTRAINT ent_ecole_lp_maitrise_chk CHECK (maitrise IN (
        'non_atteints', 'partiellement_atteints', 'atteints', 'depasses')),
    CONSTRAINT ent_ecole_lp_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ecole_lp_annee_fk FOREIGN KEY (annee_id) REFERENCES public.ent_annee_scolaire (id) ON DELETE RESTRICT
);

-- Bilan d'une période : appréciation courte et visa du directeur, qui fige les positions de la période.
CREATE TABLE IF NOT EXISTS public.ent_ecole_livret_periode (
    etablissement_id  UUID NOT NULL,
    annee_id          UUID NOT NULL,
    eleve_id          UUID NOT NULL,
    periode           TEXT NOT NULL,
    appreciation      TEXT,
    redige_par        UUID,
    visa_le           TIMESTAMPTZ,
    visa_par          UUID,
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, annee_id, eleve_id, periode),
    CONSTRAINT ent_ecole_lper_periode_chk CHECK (periode IN ('T1', 'T2', 'T3', 'S1', 'S2')),
    CONSTRAINT ent_ecole_lper_apprec_chk CHECK (appreciation IS NULL OR char_length(btrim(appreciation)) BETWEEN 1 AND 600),
    CONSTRAINT ent_ecole_lper_visa_chk CHECK ((visa_le IS NULL) = (visa_par IS NULL)),
    CONSTRAINT ent_ecole_lper_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ecole_lper_annee_fk FOREIGN KEY (annee_id) REFERENCES public.ent_annee_scolaire (id) ON DELETE RESTRICT
);

-- Une période visée est figée : ni positions ni appréciation ne changent ; rien ne se supprime.
-- Exception : repointage de `eleve_id` par une fusion de fiches.
CREATE OR REPLACE FUNCTION public.ent_trg_ecole_livret_position_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_visa TIMESTAMPTZ;
    r public.ent_ecole_livret_position;
BEGIN
    IF TG_OP = 'UPDATE' AND public.ent_fusion_en_cours()
       AND (to_jsonb(NEW) - 'eleve_id') = (to_jsonb(OLD) - 'eleve_id') THEN
        RETURN NEW;
    END IF;
    IF TG_OP = 'DELETE' THEN
        r := OLD;
    ELSE
        r := NEW;
    END IF;
    SELECT visa_le INTO v_visa FROM public.ent_ecole_livret_periode
     WHERE etablissement_id = r.etablissement_id AND annee_id = r.annee_id AND eleve_id = r.eleve_id AND periode = r.periode;
    IF v_visa IS NOT NULL THEN
        RAISE EXCEPTION 'livret : période visée, la rouvrir d''abord' USING ERRCODE = 'check_violation';
    END IF;
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    RETURN NEW;
END
$$;
DROP TRIGGER IF EXISTS ent_ecole_livret_position_garde ON public.ent_ecole_livret_position;
CREATE TRIGGER ent_ecole_livret_position_garde BEFORE INSERT OR UPDATE OR DELETE ON public.ent_ecole_livret_position
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_ecole_livret_position_garde();

CREATE OR REPLACE FUNCTION public.ent_trg_ecole_livret_periode_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'UPDATE' AND public.ent_fusion_en_cours()
       AND (to_jsonb(NEW) - 'eleve_id') = (to_jsonb(OLD) - 'eleve_id') THEN
        RETURN NEW;
    END IF;
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'livret : un bilan de période ne se supprime pas' USING ERRCODE = 'check_violation';
    END IF;
    -- Visée : seule la réouverture (visa remis à NULL, rien d'autre ne change) est permise.
    IF OLD.visa_le IS NOT NULL AND NOT (NEW.visa_le IS NULL AND NEW.visa_par IS NULL
        AND NEW.appreciation IS NOT DISTINCT FROM OLD.appreciation) THEN
        RAISE EXCEPTION 'livret : période visée, la rouvrir d''abord' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END
$$;
DROP TRIGGER IF EXISTS ent_ecole_livret_periode_garde ON public.ent_ecole_livret_periode;
CREATE TRIGGER ent_ecole_livret_periode_garde BEFORE UPDATE OR DELETE ON public.ent_ecole_livret_periode
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_ecole_livret_periode_garde();

SELECT ent_rls_poser(ARRAY['ent_ecole_livret_position', 'ent_ecole_livret_periode']);
