-- CG18 (socle 48) : reprise des immobilisations avec leurs amortissements antérieurs et balance N-1 pour la colonne comparative.

ALTER TABLE public.ent_cg_immobilisation ADD COLUMN IF NOT EXISTS cumul_repris_centimes BIGINT NOT NULL DEFAULT 0;
ALTER TABLE public.ent_cg_immobilisation ADD COLUMN IF NOT EXISTS reprise_le DATE;
ALTER TABLE public.ent_cg_immobilisation ADD COLUMN IF NOT EXISTS duree_restante_mois INTEGER;
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_cg_immobilisation_reprise_chk') THEN
        ALTER TABLE public.ent_cg_immobilisation ADD CONSTRAINT ent_cg_immobilisation_reprise_chk CHECK (
            cumul_repris_centimes BETWEEN 0 AND cout_centimes
            AND (reprise_le IS NOT NULL OR (cumul_repris_centimes = 0 AND duree_restante_mois IS NULL))
            AND (duree_restante_mois IS NULL OR duree_restante_mois BETWEEN 1 AND 600));
    END IF;
END
$$;

CREATE TABLE IF NOT EXISTS public.ent_cg_balance_n1 (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    exercice_id UUID NOT NULL,
    compte_numero TEXT NOT NULL CHECK (compte_numero ~ '^[1-7][0-9]{1,9}$'),
    solde_centimes BIGINT NOT NULL,
    saisi_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    saisi_le TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (etablissement_id, exercice_id, compte_numero),
    CONSTRAINT ent_cg_balance_n1_exercice_fk FOREIGN KEY (etablissement_id, exercice_id)
        REFERENCES public.ent_cg_exercice (etablissement_id, id) ON DELETE RESTRICT
);

DO $$
DECLARE
    v_def TEXT;
    v_actions TEXT[];
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO v_def FROM pg_constraint c
     WHERE c.conrelid = 'public.ent_cg_geste'::regclass AND c.conname = 'ent_cg_geste_action_check';
    SELECT COALESCE(array_agg(DISTINCT m[1]), ARRAY[]::TEXT[]) INTO v_actions
      FROM regexp_matches(COALESCE(v_def, ''), '([a-z][a-z0-9]*_[a-z_0-9]+)', 'g') AS m;
    v_actions := v_actions || ARRAY['immobilisations_reprises', 'balance_n1_reprise'];
    ALTER TABLE public.ent_cg_geste DROP CONSTRAINT IF EXISTS ent_cg_geste_action_check;
    EXECUTE format('ALTER TABLE public.ent_cg_geste ADD CONSTRAINT ent_cg_geste_action_check CHECK (action = ANY (%L::text[]))',
                   (SELECT array_agg(DISTINCT a) FROM unnest(v_actions) AS a));
END
$$;

SELECT ent_rls_poser(ARRAY['ent_cg_balance_n1']);
