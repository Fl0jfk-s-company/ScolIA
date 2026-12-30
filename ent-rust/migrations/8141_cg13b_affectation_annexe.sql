-- CG13b (socle 48) : affectation du résultat par délibération (CGA-347) et textes de l'annexe.

CREATE TABLE IF NOT EXISTS public.ent_cg_affectation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    exercice_id UUID NOT NULL,
    organe TEXT NOT NULL CHECK (length(btrim(organe)) BETWEEN 1 AND 120),
    date_deliberation DATE NOT NULL,
    reference TEXT NOT NULL CHECK (length(btrim(reference)) BETWEEN 1 AND 160),
    resultat_centimes BIGINT NOT NULL CHECK (resultat_centimes <> 0),
    ecriture_id UUID NOT NULL,
    saisi_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    saisi_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_cg_affectation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_affectation_exercice_fk FOREIGN KEY (etablissement_id, exercice_id)
        REFERENCES public.ent_cg_exercice (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_affectation_ecriture_fk FOREIGN KEY (etablissement_id, ecriture_id)
        REFERENCES public.ent_cg_ecriture (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_cg_affectation_exercice_idx ON public.ent_cg_affectation (etablissement_id, exercice_id);

CREATE TABLE IF NOT EXISTS public.ent_cg_annexe_texte (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    exercice_id UUID NOT NULL,
    rubrique TEXT NOT NULL CHECK (rubrique IN ('regles_methodes', 'faits_marquants', 'engagements_hors_bilan', 'effectif', 'remunerations')),
    texte TEXT NOT NULL CHECK (length(texte) BETWEEN 1 AND 8000),
    modifie_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    modifie_le TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (etablissement_id, exercice_id, rubrique),
    CONSTRAINT ent_cg_annexe_texte_exercice_fk FOREIGN KEY (etablissement_id, exercice_id)
        REFERENCES public.ent_cg_exercice (etablissement_id, id) ON DELETE RESTRICT
);

DROP TRIGGER IF EXISTS ent_cg_affectation_ajout_seul ON public.ent_cg_affectation;
CREATE TRIGGER ent_cg_affectation_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_affectation
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_ajout_seul();

DO $$
DECLARE
    v_def TEXT;
    v_actions TEXT[];
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO v_def FROM pg_constraint c
     WHERE c.conrelid = 'public.ent_cg_geste'::regclass AND c.conname = 'ent_cg_geste_action_check';
    SELECT COALESCE(array_agg(DISTINCT m[1]), ARRAY[]::TEXT[]) INTO v_actions
      FROM regexp_matches(COALESCE(v_def, ''), '([a-z][a-z0-9]*_[a-z_0-9]+)', 'g') AS m;
    v_actions := v_actions || ARRAY['resultat_affecte', 'annexe_texte', 'cvn_recensee'];
    ALTER TABLE public.ent_cg_geste DROP CONSTRAINT IF EXISTS ent_cg_geste_action_check;
    EXECUTE format('ALTER TABLE public.ent_cg_geste ADD CONSTRAINT ent_cg_geste_action_check CHECK (action = ANY (%L::text[]))',
                   (SELECT array_agg(DISTINCT a) FROM unnest(v_actions) AS a));
END
$$;

SELECT ent_rls_poser(ARRAY['ent_cg_affectation', 'ent_cg_annexe_texte']);
