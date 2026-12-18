-- 2720 — Socle 36, lot SO0 « correctifs urgents » (36_SUIVI_SOCIAL.md §2.2, §23 MIG-1 à MIG-3, §25).
--
-- 1. `ent_sui_famille_autorisee` (DSOC-03, R-SOC14) : seule règle d'accès d'un compte « famille » au suivi
--    psychologique d'un élève (lien actif AVEC autorité parentale, aucune interdiction en cours, élève mineur) ; même
--    source de vérité que la santé (`ent_san_famille_autorisee`, 720).
-- 2. `ent_psy_dossier_instantane` (DSOC-07) : chaque écriture du dossier psychologue est figée en ajout seul (contenu
--    scellé copié tel quel : il reste lisible avec la clé et l'AAD de `ent_psy_dossier`). La ligne courante existante
--    est reprise à la pose (rétroactif, rejouable).
-- 3. Gel des notes cliniques (DSOC-06, R-SOC5) : plus aucune note n'entre dans la base principale (entretien, rendez-vous,
--    dossier) ; le contenu hérité reste lisible du seul psychologue jusqu'au cabinet (SO8). Le gel est tenu par
--    déclencheur ; le motif d'un rendez-vous (coordination) n'est pas concerné.
-- 4. Clés composites (DSOC-10) : les tables psy référencent l'élève par `(etablissement_id, eleve_id)` ; la référence
--    au compte auteur (`ent_user`) est retirée (colonne conservée) pour qu'un compte supprimé ne bloque ni n'orpheline.
-- Additive, aucune donnée modifiée. Règle 38 : en fin de tableau MIGRATIONS ; les fonctions portent leur `search_path`.

-- ─────────────────────────── 1. Accès des familles au suivi psychologique ───────────────────────────
CREATE OR REPLACE FUNCTION public.ent_sui_famille_autorisee(p_etab UUID, p_compte UUID, p_eleve UUID)
RETURNS BOOLEAN
LANGUAGE sql STABLE
SET search_path = pg_catalog, public, pg_temp
AS $$
    SELECT public.ent_san_famille_autorisee(p_etab, p_compte, p_eleve)
$$;

-- ─────────────────────────── 4. Clés composites (avant les instantanés) ───────────────────────────
DO $$
DECLARE
    v_table TEXT;
    v_fk RECORD;
BEGIN
    FOREACH v_table IN ARRAY ARRAY['ent_psy_entretien', 'ent_psy_rdv', 'ent_psy_dossier'] LOOP
        -- Retire les références simples vers l'élève (par `id` seul) et vers le compte auteur.
        FOR v_fk IN
            SELECT c.conname
              FROM pg_catalog.pg_constraint c
             WHERE c.conrelid = ('public.' || v_table)::regclass
               AND c.contype = 'f'
               AND array_length(c.conkey, 1) = 1
               AND c.confrelid IN ('public.ent_eleve'::regclass, 'public.ent_user'::regclass)
        LOOP
            EXECUTE format('ALTER TABLE public.%I DROP CONSTRAINT %I', v_table, v_fk.conname);
        END LOOP;
        IF NOT EXISTS (SELECT 1 FROM pg_catalog.pg_constraint WHERE conname = v_table || '_eleve_fkey') THEN
            EXECUTE format(
                'ALTER TABLE public.%I ADD CONSTRAINT %I FOREIGN KEY (etablissement_id, eleve_id)
                     REFERENCES public.ent_eleve (etablissement_id, id) NOT VALID',
                v_table, v_table || '_eleve_fkey');
            EXECUTE format('ALTER TABLE public.%I VALIDATE CONSTRAINT %I', v_table, v_table || '_eleve_fkey');
        END IF;
    END LOOP;
END $$;

-- ─────────────────────────── 3. Gel des notes cliniques ───────────────────────────
CREATE OR REPLACE FUNCTION public.ent_trg_psy_gel_notes() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_champ TEXT := CASE TG_TABLE_NAME WHEN 'ent_psy_rdv' THEN 'note_interne' ELSE 'note_confidentielle' END;
    v_nouveau TEXT := COALESCE(to_jsonb(NEW) ->> v_champ, '');
    v_ancien TEXT;
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF v_nouveau <> '' THEN
            RAISE EXCEPTION 'suivi psychologique : les notes cliniques ne s''écrivent plus dans la base principale (cabinet requis)'
                USING ERRCODE = 'check_violation';
        END IF;
        RETURN NEW;
    END IF;
    v_ancien := COALESCE(to_jsonb(OLD) ->> v_champ, '');
    -- Un contenu hérité peut être rescellé (rotation de clé) ou détruit ; une note ne naît jamais d'une mise à jour.
    IF v_ancien = '' AND v_nouveau <> '' THEN
        RAISE EXCEPTION 'suivi psychologique : les notes cliniques ne s''écrivent plus dans la base principale (cabinet requis)'
            USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END
$$;

DROP TRIGGER IF EXISTS ent_psy_entretien_gel_notes ON public.ent_psy_entretien;
CREATE TRIGGER ent_psy_entretien_gel_notes
    BEFORE INSERT OR UPDATE ON public.ent_psy_entretien
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_psy_gel_notes();
DROP TRIGGER IF EXISTS ent_psy_rdv_gel_notes ON public.ent_psy_rdv;
CREATE TRIGGER ent_psy_rdv_gel_notes
    BEFORE INSERT OR UPDATE ON public.ent_psy_rdv
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_psy_gel_notes();
DROP TRIGGER IF EXISTS ent_psy_dossier_gel_notes ON public.ent_psy_dossier;
CREATE TRIGGER ent_psy_dossier_gel_notes
    BEFORE INSERT OR UPDATE ON public.ent_psy_dossier
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_psy_gel_notes();

-- ─────────────────────────── 2. Instantanés du dossier ───────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_psy_dossier_instantane (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    dossier_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    numero INTEGER NOT NULL CHECK (numero >= 1),
    -- Contenu scellé copié de `ent_psy_dossier` (même clé, même AAD : table `ent_psy_dossier`, colonne, id du dossier).
    axes_suivi TEXT NOT NULL,
    contacts_externes TEXT NOT NULL,
    note_confidentielle TEXT NOT NULL,
    suivi_actif BOOLEAN NOT NULL,
    signale_famille BOOLEAN NOT NULL,
    ecrit_par UUID NOT NULL,
    ecrit_le TIMESTAMPTZ NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_psy_dossier_instantane_uq UNIQUE (dossier_id, numero),
    CONSTRAINT ent_psy_dossier_instantane_dossier_fk
        FOREIGN KEY (dossier_id) REFERENCES public.ent_psy_dossier (id) ON DELETE CASCADE,
    CONSTRAINT ent_psy_dossier_instantane_eleve_fk
        FOREIGN KEY (etablissement_id, eleve_id) REFERENCES public.ent_eleve (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_psy_dossier_instantane_eleve_idx
    ON public.ent_psy_dossier_instantane (etablissement_id, eleve_id, numero DESC);

CREATE OR REPLACE FUNCTION public.ent_trg_psy_dossier_instantane_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    -- Seule la destruction du dossier lui-même (parent déjà supprimé : cascade) emporte ses instantanés.
    IF TG_OP = 'DELETE' AND NOT EXISTS (SELECT 1 FROM public.ent_psy_dossier d WHERE d.id = OLD.dossier_id) THEN
        RETURN OLD;
    END IF;
    RAISE EXCEPTION 'instantané du dossier psychologue figé (ajout seul)' USING ERRCODE = 'check_violation';
END
$$;
DROP TRIGGER IF EXISTS ent_psy_dossier_instantane_ajout_seul ON public.ent_psy_dossier_instantane;
CREATE TRIGGER ent_psy_dossier_instantane_ajout_seul
    BEFORE UPDATE OR DELETE ON public.ent_psy_dossier_instantane
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_psy_dossier_instantane_ajout_seul();
DROP TRIGGER IF EXISTS ent_psy_dossier_instantane_troncature ON public.ent_psy_dossier_instantane;
CREATE TRIGGER ent_psy_dossier_instantane_troncature
    BEFORE TRUNCATE ON public.ent_psy_dossier_instantane
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_psy_dossier_instantane_ajout_seul();

-- Chaque écriture du dossier (création ou mise à jour) est figée dans la même transaction.
CREATE OR REPLACE FUNCTION public.ent_trg_psy_dossier_figer() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    INSERT INTO public.ent_psy_dossier_instantane
        (etablissement_id, dossier_id, eleve_id, numero, axes_suivi, contacts_externes, note_confidentielle,
         suivi_actif, signale_famille, ecrit_par, ecrit_le)
    SELECT NEW.etablissement_id, NEW.id, NEW.eleve_id,
           COALESCE((SELECT max(i.numero) FROM public.ent_psy_dossier_instantane i WHERE i.dossier_id = NEW.id), 0) + 1,
           NEW.axes_suivi, NEW.contacts_externes, NEW.note_confidentielle,
           NEW.suivi_actif, NEW.signale_famille, NEW.updated_by_user_id, NEW.updated_at;
    RETURN NEW;
END
$$;
DROP TRIGGER IF EXISTS ent_psy_dossier_figer ON public.ent_psy_dossier;
CREATE TRIGGER ent_psy_dossier_figer
    AFTER INSERT OR UPDATE ON public.ent_psy_dossier
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_psy_dossier_figer();

-- Reprise : la ligne courante de chaque dossier existant est figée (rejouable : une seule fois par dossier).
INSERT INTO public.ent_psy_dossier_instantane
    (etablissement_id, dossier_id, eleve_id, numero, axes_suivi, contacts_externes, note_confidentielle,
     suivi_actif, signale_famille, ecrit_par, ecrit_le)
SELECT d.etablissement_id, d.id, d.eleve_id, 1, d.axes_suivi, d.contacts_externes, d.note_confidentielle,
       d.suivi_actif, d.signale_famille, d.updated_by_user_id, d.updated_at
  FROM public.ent_psy_dossier d
 WHERE NOT EXISTS (SELECT 1 FROM public.ent_psy_dossier_instantane i WHERE i.dossier_id = d.id);

SELECT public.ent_rls_poser(ARRAY['ent_psy_dossier_instantane']);
