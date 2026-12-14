-- 2804 — Socle 40, lot R1 : non-repas (cause codée, idempotents) et vue de droit.
--
-- Un non-repas est un fait daté : un repas dû qu'une cause retire (sortie, stage, exclusion, absence, décision du
-- secrétariat…). Les socles sources (5, 12, 13, 39, 41, 42) l'écrivent par le port `retirer_repas`, idempotent :
-- rejouer le même fait ne crée rien. Aucun motif libre (R-RS7) ; une ligne ne se supprime pas, elle s'annule.
-- Les dispenses de R0 (`ent_eleve_dispense_repas`) restent la saisie des familles et du secrétariat ; la vue
-- `ent_repas_non_repas_v` unit les deux pour que la fonction de droit lise UN seul flux.
-- Règle 38 : en fin de tableau MIGRATIONS ; les fonctions portent leur `search_path`.

CREATE TABLE IF NOT EXISTS public.ent_repas_non_repas (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    eleve_id          UUID NOT NULL,
    activite_id       UUID NOT NULL,
    jour              DATE NOT NULL,
    cause             TEXT NOT NULL,
    source_socle      TEXT NOT NULL,
    source_id         UUID,
    pose_par          UUID,
    annule_le         TIMESTAMPTZ,
    annule_par        UUID,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repas_non_repas_cause_chk CHECK (cause IN (
        'fermeture', 'exclusion', 'sortie_scolaire', 'voyage', 'stage', 'internat_absent', 'absence_justifiee',
        'absence_annoncee', 'panier_famille', 'annulation_famille', 'decision_etablissement', 'rendez_vous', 'autre')),
    CONSTRAINT ent_repas_non_repas_source_chk CHECK (source_socle IN (
        'calendrier', 'absence', 'discipline', 'sante', 'stage', 'internat', 'sortie', 'famille', 'etablissement')),
    CONSTRAINT ent_repas_non_repas_annule_chk CHECK (annule_le IS NOT NULL OR annule_par IS NULL),
    CONSTRAINT ent_repas_non_repas_eleve_fkey
        FOREIGN KEY (etablissement_id, eleve_id) REFERENCES public.ent_eleve (etablissement_id, id),
    CONSTRAINT ent_repas_non_repas_activite_fkey
        FOREIGN KEY (etablissement_id, activite_id) REFERENCES public.ent_repas_activite (etablissement_id, id)
);

-- Idempotence : un même fait source (même cause, même source) ne s'écrit qu'une fois pour un élève, un service et
-- un jour tant qu'il est actif. Sans identifiant de source (saisie du secrétariat), on distingue par la cause.
CREATE UNIQUE INDEX IF NOT EXISTS ent_repas_non_repas_fait_uq
    ON public.ent_repas_non_repas (etablissement_id, eleve_id, activite_id, jour, cause, source_socle,
                                   COALESCE(source_id, '00000000-0000-0000-0000-000000000000'::uuid))
    WHERE annule_le IS NULL;

CREATE INDEX IF NOT EXISTS ent_repas_non_repas_eleve_idx
    ON public.ent_repas_non_repas (etablissement_id, eleve_id, jour);
CREATE INDEX IF NOT EXISTS ent_repas_non_repas_source_idx
    ON public.ent_repas_non_repas (etablissement_id, source_socle, source_id) WHERE source_id IS NOT NULL;

-- Une ligne ne se supprime pas ; seule l'annulation (avec son auteur) est possible, et elle ne se défait pas.
CREATE OR REPLACE FUNCTION public.ent_trg_repas_non_repas_fait() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'non-repas : une ligne ne se supprime pas (annuler)' USING ERRCODE = 'check_violation';
    END IF;
    -- Fusion de deux fiches d'élève : seul le repointage de `eleve_id` est permis (drapeau posé par la fusion).
    IF public.ent_fusion_en_cours() AND (to_jsonb(NEW) - 'eleve_id') = (to_jsonb(OLD) - 'eleve_id') THEN
        RETURN NEW;
    END IF;
    IF (NEW.id, NEW.etablissement_id, NEW.eleve_id, NEW.activite_id, NEW.jour, NEW.cause, NEW.source_socle,
        NEW.source_id, NEW.pose_par, NEW.cree_le)
       IS DISTINCT FROM
       (OLD.id, OLD.etablissement_id, OLD.eleve_id, OLD.activite_id, OLD.jour, OLD.cause, OLD.source_socle,
        OLD.source_id, OLD.pose_par, OLD.cree_le) THEN
        RAISE EXCEPTION 'non-repas : seule l''annulation est possible' USING ERRCODE = 'check_violation';
    END IF;
    IF OLD.annule_le IS NOT NULL AND (NEW.annule_le IS DISTINCT FROM OLD.annule_le
                                      OR NEW.annule_par IS DISTINCT FROM OLD.annule_par) THEN
        RAISE EXCEPTION 'non-repas : une annulation ne se défait pas' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END
$$;

DROP TRIGGER IF EXISTS ent_repas_non_repas_fait ON public.ent_repas_non_repas;
CREATE TRIGGER ent_repas_non_repas_fait
    BEFORE UPDATE OR DELETE ON public.ent_repas_non_repas
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_repas_non_repas_fait();

-- Un seul flux de non-repas actifs : ceux des socles et les dispenses non annulées (l'ancien code `panier_fourni`
-- devient `panier_famille` ; la famille pose `famille`, le personnel `etablissement`).
CREATE OR REPLACE VIEW public.ent_repas_non_repas_v WITH (security_invoker = true) AS
SELECT n.etablissement_id, n.eleve_id, n.activite_id, n.jour, n.cause, n.source_socle
  FROM public.ent_repas_non_repas n
 WHERE n.annule_le IS NULL
UNION ALL
SELECT d.etablissement_id, d.eleve_id, d.activite_id, d.jour,
       CASE d.cause WHEN 'panier_fourni' THEN 'panier_famille' ELSE d.cause END,
       CASE d.source WHEN 'parent' THEN 'famille' ELSE 'etablissement' END
  FROM public.ent_eleve_dispense_repas d
 WHERE NOT d.annulee;

SELECT ent_rls_poser(ARRAY['ent_repas_non_repas']);
