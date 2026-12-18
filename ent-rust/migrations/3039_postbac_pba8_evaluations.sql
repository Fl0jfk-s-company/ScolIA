-- 3039 — Socle 51, lot PBA8 (complément) : export des évaluations du semestre vers le CFA (PBA-212, événement `interop.envoi`).
-- Ajoute la nature « evaluations » aux exports figés et une table de lignes (moyenne par matière sur la période, calculée à
-- l'arrêt de l'export, jamais recalculée). Additive et rejouable. Aucune colonne JSON.

ALTER TABLE public.ent_apprentissage_export DROP CONSTRAINT IF EXISTS ent_apprentissage_export_nature_check;
ALTER TABLE public.ent_apprentissage_export ADD CONSTRAINT ent_apprentissage_export_nature_check CHECK (nature IN ('assiduite', 'evaluations'));
ALTER TABLE public.ent_apprentissage_echange_champ DROP CONSTRAINT IF EXISTS ent_apprentissage_echange_champ_champ_check;
ALTER TABLE public.ent_apprentissage_echange_champ ADD CONSTRAINT ent_apprentissage_echange_champ_champ_check
    CHECK (champ IN ('jours_centre_attendus', 'jours_absents', 'heures_realisees', 'etat_contrat', 'dates_contrat', 'moyennes_matieres'));

CREATE TABLE IF NOT EXISTS public.ent_apprentissage_export_evaluation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    export_id UUID NOT NULL,
    contrat_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    reference_source TEXT,
    matiere_code TEXT NOT NULL,
    matiere_libelle TEXT NOT NULL,
    moyenne_sur_20 NUMERIC(5, 2) NOT NULL CHECK (moyenne_sur_20 BETWEEN 0 AND 20),
    nb_notes INTEGER NOT NULL CHECK (nb_notes >= 1),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_apprentissage_export_evaluation_export_fk FOREIGN KEY (etablissement_id, export_id)
        REFERENCES public.ent_apprentissage_export (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_apprentissage_export_evaluation_contrat_fk FOREIGN KEY (etablissement_id, contrat_id)
        REFERENCES public.ent_apprentissage_contrat (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_apprentissage_export_evaluation_idx ON public.ent_apprentissage_export_evaluation (etablissement_id, export_id);

DROP TRIGGER IF EXISTS ent_apprentissage_export_evaluation_fige ON public.ent_apprentissage_export_evaluation;
CREATE TRIGGER ent_apprentissage_export_evaluation_fige BEFORE UPDATE OR DELETE ON public.ent_apprentissage_export_evaluation
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_apprentissage_echange_fige();
DROP TRIGGER IF EXISTS ent_apprentissage_export_evaluation_sans_truncate ON public.ent_apprentissage_export_evaluation;
CREATE TRIGGER ent_apprentissage_export_evaluation_sans_truncate BEFORE TRUNCATE ON public.ent_apprentissage_export_evaluation
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_apprentissage_echange_fige();

SELECT ent_rls_poser(ARRAY['ent_apprentissage_export_evaluation']);
