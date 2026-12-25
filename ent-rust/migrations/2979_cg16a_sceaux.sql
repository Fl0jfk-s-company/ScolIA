-- 2979 — Socle 48 (comptabilité), lot CG16a : **sceaux** d'inaltérabilité (`48_COMPTABILITE.md` §9.3, R-CG10, K-CG4). Un sceau fige,
-- à un instant, la tête de chaque journal d'un exercice (dernier numéro et empreinte chaînée) ; son empreinte globale est signée
-- (HMAC-SHA256 sous le secret serveur). Sceau et têtes sont en ajout seul : ni modification ni suppression (déclencheur). Le contrôle
-- du service relit les écritures validées et compare : toute altération d'une écriture scellée se détecte. Aucune colonne JSON ni
-- tableau (D-036). Additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_cg_sceau (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    exercice_id UUID NOT NULL,
    numero INTEGER NOT NULL CHECK (numero >= 1),
    nb_ecritures BIGINT NOT NULL CHECK (nb_ecritures >= 0),
    empreinte TEXT NOT NULL CHECK (empreinte ~ '^[0-9a-f]{64}$'),
    signature TEXT NOT NULL CHECK (signature ~ '^[0-9a-f]{64}$'),
    scelle_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    scelle_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_sceau_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_sceau_numero_uq UNIQUE (etablissement_id, exercice_id, numero),
    CONSTRAINT ent_cg_sceau_exercice_fk FOREIGN KEY (etablissement_id, exercice_id)
        REFERENCES public.ent_cg_exercice (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_cg_sceau_tete (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sceau_id UUID NOT NULL,
    journal_code TEXT NOT NULL CHECK (length(btrim(journal_code)) BETWEEN 1 AND 10),
    dernier_numero BIGINT NOT NULL CHECK (dernier_numero >= 1),
    empreinte TEXT NOT NULL CHECK (empreinte ~ '^[0-9a-f]{64}$'),
    CONSTRAINT ent_cg_sceau_tete_uq UNIQUE (etablissement_id, sceau_id, journal_code),
    CONSTRAINT ent_cg_sceau_tete_sceau_fk FOREIGN KEY (etablissement_id, sceau_id)
        REFERENCES public.ent_cg_sceau (etablissement_id, id) ON DELETE RESTRICT
);

CREATE OR REPLACE FUNCTION public.ent_trg_cg_sceau_ajout_seul() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'sceau comptable : ajout seul (ni modification ni suppression)';
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_sceau_ajout_seul ON public.ent_cg_sceau;
CREATE TRIGGER ent_cg_sceau_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_sceau
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_sceau_ajout_seul();
DROP TRIGGER IF EXISTS ent_cg_sceau_tete_ajout_seul ON public.ent_cg_sceau_tete;
CREATE TRIGGER ent_cg_sceau_tete_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_sceau_tete
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_sceau_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_cg_sceau', 'ent_cg_sceau_tete']);

DO $$
DECLARE
    v_def TEXT;
    v_actions TEXT[];
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO v_def FROM pg_constraint c
     WHERE c.conrelid = 'public.ent_cg_geste'::regclass AND c.conname = 'ent_cg_geste_action_check';
    SELECT COALESCE(array_agg(DISTINCT m[1]), ARRAY[]::TEXT[]) INTO v_actions
      FROM regexp_matches(COALESCE(v_def, ''), '([a-z][a-z0-9]*_[a-z_0-9]+)', 'g') AS m;
    v_actions := v_actions || ARRAY['sceau_pose', 'sceaux_controles'];
    ALTER TABLE public.ent_cg_geste DROP CONSTRAINT IF EXISTS ent_cg_geste_action_check;
    EXECUTE format('ALTER TABLE public.ent_cg_geste ADD CONSTRAINT ent_cg_geste_action_check CHECK (action = ANY (%L::text[]))',
                   (SELECT array_agg(DISTINCT a) FROM unnest(v_actions) AS a));
END
$$;
