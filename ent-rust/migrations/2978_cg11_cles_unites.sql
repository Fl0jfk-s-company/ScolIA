-- 2978 — Socle 48 (comptabilité), lot CG11 : clés de répartition des charges communes et unités d'œuvre (`48_COMPTABILITE.md` §16).
-- Une clé (surface, effectifs ou manuelle) fixe un poids par section d'un même axe ; elle répartit le montant d'une ligne de charge
-- ou de produit en brouillard (service, plus grand reste, somme exacte). Une unité d'œuvre (repas, nuitée, élève, jour) donne la
-- quantité d'une section sur un exercice, dont le service tire le coût de revient. Aucune donnée nominative, aucune colonne JSON ni
-- tableau (D-036). Additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_cg_cle_repartition (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    code TEXT NOT NULL CHECK (code ~ '^[a-z0-9_]{2,40}$'),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 120),
    mode TEXT NOT NULL CHECK (mode IN ('surface', 'effectifs', 'manuelle')),
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_cle_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_cle_code_uq UNIQUE (etablissement_id, entite_id, code),
    CONSTRAINT ent_cg_cle_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_cg_cle_part (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    cle_id UUID NOT NULL,
    section_id UUID NOT NULL,
    poids BIGINT NOT NULL CHECK (poids > 0 AND poids <= 1000000000),
    CONSTRAINT ent_cg_cle_part_uq UNIQUE (etablissement_id, cle_id, section_id),
    CONSTRAINT ent_cg_cle_part_cle_fk FOREIGN KEY (etablissement_id, cle_id)
        REFERENCES public.ent_cg_cle_repartition (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_cg_cle_part_section_fk FOREIGN KEY (etablissement_id, section_id)
        REFERENCES public.ent_cg_section (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_cg_unite_oeuvre (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    exercice_id UUID NOT NULL,
    section_id UUID NOT NULL,
    code TEXT NOT NULL CHECK (code IN ('repas', 'nuitee', 'eleve', 'jour')),
    quantite BIGINT NOT NULL CHECK (quantite > 0 AND quantite <= 1000000000),
    saisi_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_unite_oeuvre_uq UNIQUE (etablissement_id, exercice_id, section_id, code),
    CONSTRAINT ent_cg_unite_oeuvre_exercice_fk FOREIGN KEY (etablissement_id, exercice_id)
        REFERENCES public.ent_cg_exercice (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_unite_oeuvre_section_fk FOREIGN KEY (etablissement_id, section_id)
        REFERENCES public.ent_cg_section (etablissement_id, id) ON DELETE RESTRICT
);

SELECT ent_rls_poser(ARRAY['ent_cg_cle_repartition', 'ent_cg_cle_part', 'ent_cg_unite_oeuvre']);

DO $$
DECLARE
    v_def TEXT;
    v_actions TEXT[];
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO v_def FROM pg_constraint c
     WHERE c.conrelid = 'public.ent_cg_geste'::regclass AND c.conname = 'ent_cg_geste_action_check';
    SELECT COALESCE(array_agg(DISTINCT m[1]), ARRAY[]::TEXT[]) INTO v_actions
      FROM regexp_matches(COALESCE(v_def, ''), '([a-z][a-z0-9]*_[a-z_0-9]+)', 'g') AS m;
    v_actions := v_actions || ARRAY['cle_repartition_definie', 'cle_repartition_appliquee', 'unite_oeuvre_saisie'];
    ALTER TABLE public.ent_cg_geste DROP CONSTRAINT IF EXISTS ent_cg_geste_action_check;
    EXECUTE format('ALTER TABLE public.ent_cg_geste ADD CONSTRAINT ent_cg_geste_action_check CHECK (action = ANY (%L::text[]))',
                   (SELECT array_agg(DISTINCT a) FROM unnest(v_actions) AS a));
END
$$;
