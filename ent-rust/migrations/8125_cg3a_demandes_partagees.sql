-- 8125 — Socle 48, lot CG3a (compléments) : demande d'achat partagée d'une discipline (CGA-314, CCG-73). Le demandeur est le
-- coordinateur ; les contributeurs ajoutent leurs lignes, attribuées à leur auteur. Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_cg_demande_contributeur (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    demande_id UUID NOT NULL,
    user_id UUID NOT NULL REFERENCES public.ent_user (id),
    ajoute_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_le TIMESTAMPTZ,
    CONSTRAINT ent_cg_demande_contributeur_uq UNIQUE (etablissement_id, demande_id, user_id),
    CONSTRAINT ent_cg_demande_contributeur_demande_fk FOREIGN KEY (etablissement_id, demande_id)
        REFERENCES public.ent_cg_demande (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_cg_demande_contributeur_user_idx ON public.ent_cg_demande_contributeur (etablissement_id, user_id);
ALTER TABLE public.ent_cg_demande_ligne ADD COLUMN IF NOT EXISTS ajoutee_par_user_id UUID REFERENCES public.ent_user (id);

SELECT ent_rls_poser(ARRAY['ent_cg_demande_contributeur']);

DO $$
DECLARE
    v_def TEXT;
    v_actions TEXT[];
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO v_def FROM pg_constraint c
     WHERE c.conrelid = 'public.ent_cg_geste'::regclass AND c.conname = 'ent_cg_geste_action_check';
    SELECT COALESCE(array_agg(DISTINCT m[1]), ARRAY[]::TEXT[]) INTO v_actions
      FROM regexp_matches(COALESCE(v_def, ''), '([a-z][a-z0-9]*_[a-z_0-9]+)', 'g') AS m;
    v_actions := v_actions || ARRAY['demande_partagee', 'demande_contributeur_retire', 'demande_ligne_ajoutee', 'demande_ligne_retiree', 'demande_lignes_importees'];
    ALTER TABLE public.ent_cg_geste DROP CONSTRAINT IF EXISTS ent_cg_geste_action_check;
    EXECUTE format('ALTER TABLE public.ent_cg_geste ADD CONSTRAINT ent_cg_geste_action_check CHECK (action = ANY (%L::text[]))',
                   (SELECT array_agg(DISTINCT a) FROM unnest(v_actions) AS a));
END
$$;
