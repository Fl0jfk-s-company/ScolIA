-- 2976 — Socle 48 (comptabilité), lot CG13a : clôture définitive d'un exercice et à-nouveaux (`48_COMPTABILITE.md` §12, CCG-83).
-- Aucune table nouvelle : les colonnes d'état de 2961 (`etat`, `clos_le`, `clos_par_user_id`) suffisent. Cette migration ajoute les
-- gestes de la clôture à la liste fermée du journal (relue dans la contrainte courante : les lots voisins y ajoutent les leurs).
-- Additive et rejouable.
DO $$
DECLARE
    v_def TEXT;
    v_actions TEXT[];
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO v_def FROM pg_constraint c
     WHERE c.conrelid = 'public.ent_cg_geste'::regclass AND c.conname = 'ent_cg_geste_action_check';
    SELECT COALESCE(array_agg(DISTINCT m[1]), ARRAY[]::TEXT[]) INTO v_actions
      FROM regexp_matches(COALESCE(v_def, ''), '([a-z][a-z0-9]*_[a-z_0-9]+)', 'g') AS m;
    v_actions := v_actions || ARRAY['a_nouveaux_generes', 'exercice_cloture'];
    ALTER TABLE public.ent_cg_geste DROP CONSTRAINT IF EXISTS ent_cg_geste_action_check;
    EXECUTE format('ALTER TABLE public.ent_cg_geste ADD CONSTRAINT ent_cg_geste_action_check CHECK (action = ANY (%L::text[]))',
                   (SELECT array_agg(DISTINCT a) FROM unnest(v_actions) AS a));
END
$$;
