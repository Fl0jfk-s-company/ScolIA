-- 8140 — Socle 48, lot CG13a : écritures d'inventaire proposées, arrêté des comptes, écritures post-arrêté, livre d'inventaire.
-- Additive et rejouable.

-- Réglages de clôture de l'entité (cochés par défaut).
ALTER TABLE public.ent_cg_entite
    ADD COLUMN IF NOT EXISTS inventaire_double_validation BOOLEAN NOT NULL DEFAULT TRUE,
    ADD COLUMN IF NOT EXISTS extourne_automatique BOOLEAN NOT NULL DEFAULT TRUE,
    ADD COLUMN IF NOT EXISTS cloture_exige_inventaire BOOLEAN NOT NULL DEFAULT TRUE;

-- Une ligne d'inventaire et son écriture (journal INV), datée du dernier jour de l'exercice.
CREATE TABLE IF NOT EXISTS public.ent_cg_inventaire (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    exercice_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('fnp', 'avoir_a_recevoir', 'cca', 'pca', 'charge_a_payer', 'produit_a_recevoir', 'provision')),
    commande_id UUID,
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 160),
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0),
    ecriture_id UUID NOT NULL,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_cg_inventaire_exercice_fk FOREIGN KEY (etablissement_id, exercice_id)
        REFERENCES public.ent_cg_exercice (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_inventaire_ecriture_fk FOREIGN KEY (etablissement_id, ecriture_id)
        REFERENCES public.ent_cg_ecriture (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_cg_inventaire_exercice_idx ON public.ent_cg_inventaire (etablissement_id, exercice_id);

-- Arrêté des comptes par l'organe compétent ; levé, jamais supprimé.
CREATE TABLE IF NOT EXISTS public.ent_cg_arrete (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    exercice_id UUID NOT NULL,
    organe TEXT NOT NULL CHECK (length(btrim(organe)) BETWEEN 1 AND 120),
    date_arrete DATE NOT NULL,
    arrete_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    arrete_le TIMESTAMPTZ NOT NULL,
    leve_par_user_id UUID REFERENCES public.ent_user (id),
    leve_le TIMESTAMPTZ,
    leve_motif TEXT CHECK (leve_motif IS NULL OR length(btrim(leve_motif)) BETWEEN 3 AND 300),
    CONSTRAINT ent_cg_arrete_exercice_fk FOREIGN KEY (etablissement_id, exercice_id)
        REFERENCES public.ent_cg_exercice (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_cg_arrete_actif_uq ON public.ent_cg_arrete (etablissement_id, exercice_id) WHERE leve_le IS NULL;

-- Écriture saisie après l'arrêté, avec son motif.
CREATE TABLE IF NOT EXISTS public.ent_cg_post_arrete (
    ecriture_id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    exercice_id UUID NOT NULL,
    motif TEXT NOT NULL CHECK (length(btrim(motif)) BETWEEN 3 AND 300),
    saisie_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    saisie_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_cg_post_arrete_ecriture_fk FOREIGN KEY (etablissement_id, ecriture_id)
        REFERENCES public.ent_cg_ecriture (etablissement_id, id) ON DELETE RESTRICT
);

-- Empreinte du livre d'inventaire scellée à la clôture.
CREATE TABLE IF NOT EXISTS public.ent_cg_livre_inventaire (
    exercice_id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    empreinte TEXT NOT NULL CHECK (empreinte ~ '^[0-9a-f]{64}$'),
    scelle_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    scelle_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_cg_livre_inventaire_exercice_fk FOREIGN KEY (etablissement_id, exercice_id)
        REFERENCES public.ent_cg_exercice (etablissement_id, id) ON DELETE RESTRICT
);

DROP TRIGGER IF EXISTS ent_cg_inventaire_ajout_seul ON public.ent_cg_inventaire;
CREATE TRIGGER ent_cg_inventaire_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_inventaire
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_ajout_seul();
DROP TRIGGER IF EXISTS ent_cg_post_arrete_ajout_seul ON public.ent_cg_post_arrete;
CREATE TRIGGER ent_cg_post_arrete_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_post_arrete
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_ajout_seul();
DROP TRIGGER IF EXISTS ent_cg_livre_inventaire_ajout_seul ON public.ent_cg_livre_inventaire;
CREATE TRIGGER ent_cg_livre_inventaire_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_livre_inventaire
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
    v_actions := v_actions || ARRAY['inventaire_passe', 'comptes_arretes', 'arrete_leve', 'ecriture_post_arrete', 'reglages_cloture'];
    ALTER TABLE public.ent_cg_geste DROP CONSTRAINT IF EXISTS ent_cg_geste_action_check;
    EXECUTE format('ALTER TABLE public.ent_cg_geste ADD CONSTRAINT ent_cg_geste_action_check CHECK (action = ANY (%L::text[]))',
                   (SELECT array_agg(DISTINCT a) FROM unnest(v_actions) AS a));
END
$$;

SELECT ent_rls_poser(ARRAY['ent_cg_inventaire', 'ent_cg_arrete', 'ent_cg_post_arrete', 'ent_cg_livre_inventaire']);
