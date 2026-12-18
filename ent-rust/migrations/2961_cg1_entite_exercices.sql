-- 2961 — Socle 48 (comptabilité), lot CG1 (`docs/socles/48_COMPTABILITE.md` §8, §9, §26, D-048) : entité comptable, exercices,
-- périodes. Une entité par établissement (R-CG4). Un exercice ne chevauche jamais un autre de la même entité ; une période
-- close ne reçoit plus d'écriture (R-CG8, contrôlé aussi par 2964). Montants en centimes, aucune colonne JSON ni tableau
-- (D-036). Additive et rejouable.
CREATE EXTENSION IF NOT EXISTS btree_gist;

-- ───────────────────────── 1. Entité comptable ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_entite (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    raison_sociale TEXT NOT NULL CHECK (length(btrim(raison_sociale)) BETWEEN 1 AND 160),
    siren TEXT CHECK (siren IS NULL OR siren ~ '^[0-9]{9}$'),
    regime TEXT NOT NULL DEFAULT 'prive_sous_contrat'
        CHECK (regime IN ('prive_sous_contrat', 'prive_hors_contrat', 'public_eple', 'autre')),
    -- D-048 : TVA non récupérable par défaut ; prorata simple seulement si le cabinet l'exige.
    tva_regime TEXT NOT NULL DEFAULT 'non_recuperable' CHECK (tva_regime IN ('non_recuperable', 'prorata', 'recuperable')),
    tva_prorata_pct NUMERIC(5, 2) CHECK (tva_prorata_pct IS NULL OR (tva_prorata_pct >= 0 AND tva_prorata_pct <= 100)),
    -- Seuil (centimes) au-delà duquel une opération diverse ne se valide pas par son auteur (R-CG23, S-4803).
    seuil_double_validation_centimes BIGINT CHECK (seuil_double_validation_centimes IS NULL OR seuil_double_validation_centimes > 0),
    entite_facturation_id UUID,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_entite_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_entite_etab_uq UNIQUE (etablissement_id),
    CONSTRAINT ent_cg_entite_facturation_fk FOREIGN KEY (etablissement_id, entite_facturation_id)
        REFERENCES public.ent_fin_entite_facturation (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_entite_prorata_chk CHECK ((tva_regime = 'prorata') = (tva_prorata_pct IS NOT NULL))
);

-- ───────────────────────── 2. Exercice ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_exercice (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    du DATE NOT NULL,
    au DATE NOT NULL,
    etat TEXT NOT NULL DEFAULT 'ouvert' CHECK (etat IN ('ouvert', 'en_cloture', 'clos')),
    clos_le TIMESTAMPTZ,
    clos_par_user_id UUID REFERENCES public.ent_user (id),
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_exercice_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_exercice_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT,
    -- Un exercice dure au plus 18 mois (premier exercice et exercice atypique, CCG-83).
    CONSTRAINT ent_cg_exercice_dates_chk CHECK (au > du AND au <= (du + INTERVAL '18 months')::date),
    CONSTRAINT ent_cg_exercice_clos_chk CHECK ((etat = 'clos') = (clos_le IS NOT NULL AND clos_par_user_id IS NOT NULL))
);
DO $$ BEGIN
    ALTER TABLE public.ent_cg_exercice ADD CONSTRAINT ent_cg_exercice_pas_de_chevauchement
        EXCLUDE USING gist (etablissement_id WITH =, entite_id WITH =, daterange(du, au, '[]') WITH &&);
EXCEPTION WHEN duplicate_object OR duplicate_table THEN NULL; END $$;

-- ───────────────────────── 3. Période ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_periode (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    exercice_id UUID NOT NULL,
    -- Premier jour de la période (un mois civil, ou la fin d'un exercice atypique) ; `fin` incluse.
    debut DATE NOT NULL,
    fin DATE NOT NULL,
    etat TEXT NOT NULL DEFAULT 'ouverte' CHECK (etat IN ('ouverte', 'close')),
    close_le TIMESTAMPTZ,
    close_par_user_id UUID REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_periode_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_periode_exercice_fk FOREIGN KEY (etablissement_id, exercice_id)
        REFERENCES public.ent_cg_exercice (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_periode_dates_chk CHECK (fin >= debut),
    CONSTRAINT ent_cg_periode_close_chk CHECK ((etat = 'close') = (close_le IS NOT NULL AND close_par_user_id IS NOT NULL))
);
DO $$ BEGIN
    ALTER TABLE public.ent_cg_periode ADD CONSTRAINT ent_cg_periode_pas_de_chevauchement
        EXCLUDE USING gist (etablissement_id WITH =, exercice_id WITH =, daterange(debut, fin, '[]') WITH &&);
EXCEPTION WHEN duplicate_object OR duplicate_table THEN NULL; END $$;
CREATE INDEX IF NOT EXISTS ent_cg_periode_exercice_idx ON public.ent_cg_periode (etablissement_id, exercice_id, debut);

-- Une période close ne se rouvre pas ; son contenu (dates) ne change pas.
CREATE OR REPLACE FUNCTION public.ent_trg_cg_periode_close() RETURNS trigger AS $$
BEGIN
    IF OLD.etat = 'close' AND (NEW.etat <> 'close' OR NEW.debut <> OLD.debut OR NEW.fin <> OLD.fin
                               OR NEW.exercice_id <> OLD.exercice_id) THEN
        RAISE EXCEPTION 'période comptable close : elle ne se rouvre pas';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_periode_close ON public.ent_cg_periode;
CREATE TRIGGER ent_cg_periode_close BEFORE UPDATE ON public.ent_cg_periode
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_periode_close();

-- Un exercice clos est immuable ; il ne se clôt que si toutes ses périodes sont closes.
CREATE OR REPLACE FUNCTION public.ent_trg_cg_exercice_clos() RETURNS trigger AS $$
BEGIN
    IF OLD.etat = 'clos' THEN
        RAISE EXCEPTION 'exercice comptable clos : immuable';
    END IF;
    IF NEW.etat = 'clos' AND EXISTS (SELECT 1 FROM public.ent_cg_periode p
                                      WHERE p.etablissement_id = NEW.etablissement_id AND p.exercice_id = NEW.id AND p.etat <> 'close') THEN
        RAISE EXCEPTION 'exercice comptable : toutes les périodes doivent être closes avant la clôture';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_exercice_clos ON public.ent_cg_exercice;
CREATE TRIGGER ent_cg_exercice_clos BEFORE UPDATE ON public.ent_cg_exercice
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_exercice_clos();

SELECT ent_rls_poser(ARRAY['ent_cg_entite', 'ent_cg_exercice', 'ent_cg_periode']);
