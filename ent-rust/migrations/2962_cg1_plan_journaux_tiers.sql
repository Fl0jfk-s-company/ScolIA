-- 2962 — Socle 48 (comptabilité), lot CG1 : plan de comptes, journaux, tiers, compteurs, journal des gestes
-- (`48_COMPTABILITE.md` §8, §26, D-048 : plan unique ANC 2018-06 livré par ScolIA, l'établissement n'ajoute que des
-- sous-comptes ; R-CG21 : aucun nom d'élève ni de famille, tiers « familles » par numéro). Additive et rejouable.

-- ───────────────────────── 1. Plan de comptes ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_compte (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    numero TEXT NOT NULL CHECK (numero ~ '^[1-9][0-9]{1,9}$'),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 160),
    classe SMALLINT NOT NULL CHECK (classe BETWEEN 1 AND 9),
    nature TEXT NOT NULL DEFAULT 'general' CHECK (nature IN ('general', 'tiers_collectif')),
    -- Sous-compte ajouté par l'établissement (le plan livré ne se modifie pas) : il porte le compte parent.
    parent_numero TEXT CHECK (parent_numero IS NULL OR parent_numero ~ '^[1-9][0-9]{1,9}$'),
    actif BOOLEAN NOT NULL DEFAULT true,
    -- Compte « sensible » : fonds propres, tiers sensibles (double validation de la saisie manuelle, §9.4).
    sensible BOOLEAN NOT NULL DEFAULT false,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_compte_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_compte_numero_uq UNIQUE (etablissement_id, entite_id, numero),
    CONSTRAINT ent_cg_compte_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_compte_classe_chk CHECK (classe = substr(numero, 1, 1)::smallint),
    -- Le sous-compte prolonge les chiffres significatifs du parent (706150 sous 706100 : « 7061 »).
    CONSTRAINT ent_cg_compte_parent_chk CHECK (parent_numero IS NULL OR (
        numero <> parent_numero AND left(numero, length(rtrim(parent_numero, '0'))) = rtrim(parent_numero, '0')))
);

-- ───────────────────────── 2. Journaux ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_journal (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    code TEXT NOT NULL CHECK (code ~ '^[A-Z0-9]{2,6}$'),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 80),
    type TEXT NOT NULL CHECK (type IN ('ventes', 'achats', 'banque', 'caisse', 'od', 'paie', 'a_nouveaux', 'cabinet')),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_journal_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_journal_code_uq UNIQUE (etablissement_id, entite_id, code),
    CONSTRAINT ent_cg_journal_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT
);

-- ───────────────────────── 3. Tiers (numéros lisibles, jamais de nom, R-CG21) ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_tiers (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    numero TEXT NOT NULL CHECK (numero ~ '^[CFSLKA][0-9]{6}$'),
    type TEXT NOT NULL CHECK (type IN ('famille', 'fournisseur', 'client', 'personnel', 'financeur', 'autre')),
    compte_collectif_id UUID NOT NULL,
    -- Compte payeur du socle 24 (type « famille ») : une seule référence, selon le type. Les références fournisseur et
    -- organisme s'ajouteront avec CG5 (additif).
    fin_compte_id UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_tiers_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_tiers_numero_uq UNIQUE (etablissement_id, entite_id, numero),
    CONSTRAINT ent_cg_tiers_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_tiers_collectif_fk FOREIGN KEY (etablissement_id, compte_collectif_id)
        REFERENCES public.ent_cg_compte (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_tiers_fin_compte_fk FOREIGN KEY (etablissement_id, fin_compte_id)
        REFERENCES public.ent_fin_compte (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_tiers_reference_chk CHECK ((type = 'famille') = (fin_compte_id IS NOT NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_cg_tiers_fin_compte_uq ON public.ent_cg_tiers (etablissement_id, entite_id, fin_compte_id)
    WHERE fin_compte_id IS NOT NULL;

-- ───────────────────────── 4. Compteurs (numéros d'écriture, de tiers) ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_compteur (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    cle TEXT NOT NULL CHECK (cle ~ '^[A-Za-z0-9_.:-]{1,120}$'),
    valeur BIGINT NOT NULL DEFAULT 0 CHECK (valeur >= 0),
    PRIMARY KEY (etablissement_id, entite_id, cle),
    CONSTRAINT ent_cg_compteur_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT
);
-- Un compteur ne recule jamais (aucun trou, aucun réemploi de numéro).
CREATE OR REPLACE FUNCTION public.ent_trg_cg_compteur_monotone() RETURNS trigger AS $$
BEGIN
    IF NEW.valeur < OLD.valeur THEN
        RAISE EXCEPTION 'compteur comptable : il ne recule pas';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_compteur_monotone ON public.ent_cg_compteur;
CREATE TRIGGER ent_cg_compteur_monotone BEFORE UPDATE ON public.ent_cg_compteur
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_compteur_monotone();

-- ───────────────────────── 5. Journal des gestes comptables (ajout seul, R-CG37) ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_geste (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    acteur_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    action TEXT NOT NULL CHECK (action IN (
        'entite_creee', 'exercice_ouvert', 'periode_close', 'compte_ajoute', 'compte_active', 'compte_desactive',
        'tiers_cree', 'ecriture_saisie', 'ecriture_recalculee', 'ecriture_validee', 'ecriture_contrepassee',
        'integrite_controlee')),
    objet_id UUID,
    detail TEXT CHECK (detail IS NULL OR detail ~ '^[a-z0-9_.:-]{1,60}$'),
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_geste_etab_id_uq UNIQUE (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_cg_geste_objet_idx ON public.ent_cg_geste (etablissement_id, objet_id, le);
CREATE OR REPLACE FUNCTION public.ent_trg_cg_ajout_seul() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'journal comptable en ajout seul : % refusé', TG_OP;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_geste_ajout_seul ON public.ent_cg_geste;
CREATE TRIGGER ent_cg_geste_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_geste
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_cg_compte', 'ent_cg_journal', 'ent_cg_tiers', 'ent_cg_compteur', 'ent_cg_geste']);
