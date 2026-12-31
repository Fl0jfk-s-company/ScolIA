-- 8129 — Socle 48, lot CG16b : dossier de description des procédures et de l'organisation comptable (R-CG65, CGA-354, PCG
-- art. 1011-2 et 1011-4), généré et versionné par exercice, en ajout seul et empreint.

CREATE TABLE IF NOT EXISTS public.ent_cg_dossier_procedures (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    exercice_id UUID NOT NULL,
    version INTEGER NOT NULL CHECK (version >= 1),
    contenu TEXT NOT NULL,
    empreinte TEXT NOT NULL CHECK (empreinte ~ '^[0-9a-f]{64}$'),
    genere_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_dossier_procedures_uq UNIQUE (etablissement_id, exercice_id, version),
    CONSTRAINT ent_cg_dossier_procedures_exercice_fk FOREIGN KEY (etablissement_id, exercice_id)
        REFERENCES public.ent_cg_exercice (etablissement_id, id) ON DELETE RESTRICT
);
DROP TRIGGER IF EXISTS ent_cg_dossier_procedures_ajout_seul ON public.ent_cg_dossier_procedures;
CREATE TRIGGER ent_cg_dossier_procedures_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_dossier_procedures
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_cg_dossier_procedures']);

DO $$
DECLARE
    v_def TEXT;
    v_actions TEXT[];
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO v_def FROM pg_constraint c
     WHERE c.conrelid = 'public.ent_cg_geste'::regclass AND c.conname = 'ent_cg_geste_action_check';
    SELECT COALESCE(array_agg(DISTINCT m[1]), ARRAY[]::TEXT[]) INTO v_actions
      FROM regexp_matches(COALESCE(v_def, ''), '([a-z][a-z0-9]*_[a-z_0-9]+)', 'g') AS m;
    v_actions := v_actions || ARRAY['dossier_procedures_genere'];
    ALTER TABLE public.ent_cg_geste DROP CONSTRAINT IF EXISTS ent_cg_geste_action_check;
    EXECUTE format('ALTER TABLE public.ent_cg_geste ADD CONSTRAINT ent_cg_geste_action_check CHECK (action = ANY (%L::text[]))',
                   (SELECT array_agg(DISTINCT a) FROM unnest(v_actions) AS a));
END
$$;
