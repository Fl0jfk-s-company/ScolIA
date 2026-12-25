-- 2977 — Socle 48 (comptabilité), lot CG13b : comptes annuels (bilan, compte de résultat) d'un exercice, en versions de travail puis
-- **figés** (`48_COMPTABILITE.md` §12, ANC 2018-06). Un état annuel est calculé des écritures validées ; la colonne N-1 reprend tel quel
-- l'état figé de l'exercice précédent. Un état figé ne change plus (déclencheur) ; un seul état figé par exercice. Montants en centimes,
-- aucune colonne JSON ni tableau (D-036). Additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_cg_etat_annuel (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    exercice_id UUID NOT NULL,
    version INTEGER NOT NULL CHECK (version >= 1),
    etat TEXT NOT NULL DEFAULT 'brouillon' CHECK (etat IN ('brouillon', 'fige')),
    total_actif_centimes BIGINT NOT NULL CHECK (total_actif_centimes >= 0),
    total_passif_centimes BIGINT NOT NULL CHECK (total_passif_centimes >= 0),
    resultat_centimes BIGINT NOT NULL,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    fige_par_user_id UUID REFERENCES public.ent_user (id),
    fige_le TIMESTAMPTZ,
    CONSTRAINT ent_cg_etat_annuel_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_etat_annuel_version_uq UNIQUE (etablissement_id, exercice_id, version),
    CONSTRAINT ent_cg_etat_annuel_exercice_fk FOREIGN KEY (etablissement_id, exercice_id)
        REFERENCES public.ent_cg_exercice (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_etat_annuel_fige_chk CHECK ((etat = 'fige') = (fige_le IS NOT NULL AND fige_par_user_id IS NOT NULL)),
    CONSTRAINT ent_cg_etat_annuel_equilibre_chk CHECK (total_actif_centimes = total_passif_centimes)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_cg_etat_annuel_fige_uq ON public.ent_cg_etat_annuel (etablissement_id, exercice_id) WHERE etat = 'fige';

CREATE TABLE IF NOT EXISTS public.ent_cg_etat_annuel_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    etat_id UUID NOT NULL,
    etat_type TEXT NOT NULL CHECK (etat_type IN ('bilan_actif', 'bilan_passif', 'resultat')),
    code TEXT NOT NULL CHECK (code ~ '^[a-z0-9_]{1,40}$'),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 160),
    ordre SMALLINT NOT NULL CHECK (ordre >= 1),
    montant_centimes BIGINT NOT NULL,
    montant_n1_centimes BIGINT,
    CONSTRAINT ent_cg_etat_annuel_ligne_uq UNIQUE (etablissement_id, etat_id, etat_type, code),
    CONSTRAINT ent_cg_etat_annuel_ligne_etat_fk FOREIGN KEY (etablissement_id, etat_id)
        REFERENCES public.ent_cg_etat_annuel (etablissement_id, id) ON DELETE RESTRICT
);

-- Gardes : un état figé ne change plus (ni lignes, ni suppression) ; seul le figeage (brouillon vers figé) modifie l'en-tête.
CREATE OR REPLACE FUNCTION public.ent_trg_cg_etat_annuel_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF OLD.etat = 'fige' THEN
            RAISE EXCEPTION 'comptes annuels figés : suppression refusée';
        END IF;
        RETURN OLD;
    END IF;
    IF OLD.etat = 'fige' THEN
        RAISE EXCEPTION 'comptes annuels figés : immuables';
    END IF;
    IF NEW.exercice_id <> OLD.exercice_id OR NEW.version <> OLD.version OR NEW.total_actif_centimes <> OLD.total_actif_centimes
       OR NEW.total_passif_centimes <> OLD.total_passif_centimes OR NEW.resultat_centimes <> OLD.resultat_centimes THEN
        RAISE EXCEPTION 'comptes annuels : seul le figeage modifie l''en-tête';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_etat_annuel_garde ON public.ent_cg_etat_annuel;
CREATE TRIGGER ent_cg_etat_annuel_garde BEFORE UPDATE OR DELETE ON public.ent_cg_etat_annuel
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_etat_annuel_garde();

CREATE OR REPLACE FUNCTION public.ent_trg_cg_etat_annuel_ligne_garde() RETURNS trigger AS $$
DECLARE
    v_etat TEXT;
BEGIN
    -- L'état d'arrivée et l'état de départ : une ligne figée ne se déplace pas non plus vers un brouillon.
    SELECT etat INTO v_etat FROM public.ent_cg_etat_annuel
     WHERE etablissement_id IN (NEW.etablissement_id, OLD.etablissement_id) AND id IN (NEW.etat_id, OLD.etat_id) AND etat = 'fige'
     LIMIT 1;
    IF v_etat = 'fige' THEN
        RAISE EXCEPTION 'comptes annuels figés : lignes immuables';
    END IF;
    RETURN COALESCE(NEW, OLD);
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_etat_annuel_ligne_garde ON public.ent_cg_etat_annuel_ligne;
CREATE TRIGGER ent_cg_etat_annuel_ligne_garde BEFORE INSERT OR UPDATE OR DELETE ON public.ent_cg_etat_annuel_ligne
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_etat_annuel_ligne_garde();

SELECT ent_rls_poser(ARRAY['ent_cg_etat_annuel', 'ent_cg_etat_annuel_ligne']);

DO $$
DECLARE
    v_def TEXT;
    v_actions TEXT[];
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO v_def FROM pg_constraint c
     WHERE c.conrelid = 'public.ent_cg_geste'::regclass AND c.conname = 'ent_cg_geste_action_check';
    SELECT COALESCE(array_agg(DISTINCT m[1]), ARRAY[]::TEXT[]) INTO v_actions
      FROM regexp_matches(COALESCE(v_def, ''), '([a-z][a-z0-9]*_[a-z_0-9]+)', 'g') AS m;
    v_actions := v_actions || ARRAY['etats_annuels_generes', 'etats_annuels_figes'];
    ALTER TABLE public.ent_cg_geste DROP CONSTRAINT IF EXISTS ent_cg_geste_action_check;
    EXECUTE format('ALTER TABLE public.ent_cg_geste ADD CONSTRAINT ent_cg_geste_action_check CHECK (action = ANY (%L::text[]))',
                   (SELECT array_agg(DISTINCT a) FROM unnest(v_actions) AS a));
END
$$;
