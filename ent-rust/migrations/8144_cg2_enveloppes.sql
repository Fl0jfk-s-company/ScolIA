-- CG2 (socle 48) : enveloppes par pôle, discipline, séjour ou projet (CGA-131 à 138), virements et dépassements en ajout seul,
-- rattachement des demandes d'achat.

CREATE TABLE IF NOT EXISTS public.ent_cg_enveloppe (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    exercice_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('pole', 'discipline', 'sejour', 'projet')),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 120),
    responsable_user_id UUID REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_cg_enveloppe_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_enveloppe_uq UNIQUE (etablissement_id, exercice_id, libelle),
    CONSTRAINT ent_cg_enveloppe_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_enveloppe_exercice_fk FOREIGN KEY (etablissement_id, exercice_id)
        REFERENCES public.ent_cg_exercice (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_cg_enveloppe_membre (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    enveloppe_id UUID NOT NULL,
    user_id UUID NOT NULL REFERENCES public.ent_user (id),
    PRIMARY KEY (etablissement_id, enveloppe_id, user_id),
    CONSTRAINT ent_cg_enveloppe_membre_fk FOREIGN KEY (etablissement_id, enveloppe_id)
        REFERENCES public.ent_cg_enveloppe (etablissement_id, id) ON DELETE RESTRICT
);

-- Crédits d'une enveloppe : dotations, virements (deux lignes opposées) et dépassements autorisés. Rien ne se réécrit.
CREATE TABLE IF NOT EXISTS public.ent_cg_enveloppe_credit (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    enveloppe_id UUID NOT NULL,
    poste TEXT NOT NULL CHECK (length(btrim(poste)) BETWEEN 1 AND 120),
    nature TEXT NOT NULL CHECK (nature IN ('dotation', 'virement', 'depassement')),
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes <> 0 AND abs(montant_centimes) <= 100000000000),
    motif TEXT CHECK (motif IS NULL OR length(btrim(motif)) BETWEEN 1 AND 300),
    saisi_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    saisi_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_cg_enveloppe_credit_fk FOREIGN KEY (etablissement_id, enveloppe_id)
        REFERENCES public.ent_cg_enveloppe (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_cg_enveloppe_credit_idx ON public.ent_cg_enveloppe_credit (etablissement_id, enveloppe_id);
DROP TRIGGER IF EXISTS ent_cg_enveloppe_credit_ajout_seul ON public.ent_cg_enveloppe_credit;
CREATE TRIGGER ent_cg_enveloppe_credit_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_enveloppe_credit
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_ajout_seul();

CREATE TABLE IF NOT EXISTS public.ent_cg_enveloppe_depassement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    enveloppe_id UUID NOT NULL,
    poste TEXT NOT NULL CHECK (length(btrim(poste)) BETWEEN 1 AND 120),
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes BETWEEN 1 AND 100000000000),
    motif TEXT NOT NULL CHECK (length(btrim(motif)) BETWEEN 1 AND 300),
    demande_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    demande_le TIMESTAMPTZ NOT NULL,
    accorde BOOLEAN,
    decide_par_user_id UUID REFERENCES public.ent_user (id),
    decide_le TIMESTAMPTZ,
    CONSTRAINT ent_cg_enveloppe_depassement_decision_chk CHECK ((accorde IS NULL) = (decide_le IS NULL)),
    CONSTRAINT ent_cg_enveloppe_depassement_tiers_chk CHECK (decide_par_user_id IS NULL OR decide_par_user_id <> demande_par_user_id),
    CONSTRAINT ent_cg_enveloppe_depassement_fk FOREIGN KEY (etablissement_id, enveloppe_id)
        REFERENCES public.ent_cg_enveloppe (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_cg_demande_enveloppe (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    demande_id UUID NOT NULL,
    enveloppe_id UUID NOT NULL,
    PRIMARY KEY (etablissement_id, demande_id),
    CONSTRAINT ent_cg_demande_enveloppe_demande_fk FOREIGN KEY (etablissement_id, demande_id)
        REFERENCES public.ent_cg_demande (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_demande_enveloppe_fk FOREIGN KEY (etablissement_id, enveloppe_id)
        REFERENCES public.ent_cg_enveloppe (etablissement_id, id) ON DELETE RESTRICT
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
    v_actions := v_actions || ARRAY['enveloppe_creee', 'enveloppe_virement', 'enveloppe_depassement', 'enveloppe_depassement_refuse', 'budget_variation'];
    ALTER TABLE public.ent_cg_geste DROP CONSTRAINT IF EXISTS ent_cg_geste_action_check;
    EXECUTE format('ALTER TABLE public.ent_cg_geste ADD CONSTRAINT ent_cg_geste_action_check CHECK (action = ANY (%L::text[]))',
                   (SELECT array_agg(DISTINCT a) FROM unnest(v_actions) AS a));
END
$$;

SELECT ent_rls_poser(ARRAY['ent_cg_enveloppe', 'ent_cg_enveloppe_membre', 'ent_cg_enveloppe_credit', 'ent_cg_enveloppe_depassement', 'ent_cg_demande_enveloppe']);
