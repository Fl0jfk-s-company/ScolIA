-- 8126 — Socle 48, lot CG5 (compléments) : collision d'IBAN avec salariés et payeurs (CGA-307 à 309, R-CG47), déclaration
-- d'intérêts (CGA-323, R-CG53), chaîne de suppléance des valideurs (CGA-304), reprise attestée des IBAN (CGA-310, R-CG48).
-- Aucun IBAN en clair ici : seule une empreinte HMAC propre à la comparaison. Additive et rejouable.

-- Levée d'une collision : proposée avec un motif, confirmée par une AUTRE personne (direction et trésorier).
CREATE TABLE IF NOT EXISTS public.ent_cg_collision_levee (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fournisseur_id UUID NOT NULL,
    iban_empreinte TEXT NOT NULL CHECK (iban_empreinte ~ '^[0-9a-f]{64}$'),
    motif TEXT NOT NULL CHECK (length(btrim(motif)) BETWEEN 3 AND 300),
    proposee_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    confirmee_par_user_id UUID REFERENCES public.ent_user (id),
    confirmee_le TIMESTAMPTZ,
    CONSTRAINT ent_cg_collision_levee_uq UNIQUE (etablissement_id, fournisseur_id, iban_empreinte),
    CONSTRAINT ent_cg_collision_levee_fk FOREIGN KEY (etablissement_id, fournisseur_id)
        REFERENCES public.ent_cg_fournisseur (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_collision_levee_deux_chk CHECK (confirmee_par_user_id IS NULL OR confirmee_par_user_id <> proposee_par_user_id),
    CONSTRAINT ent_cg_collision_levee_conf_chk CHECK ((confirmee_par_user_id IS NULL) = (confirmee_le IS NULL))
);

-- Déclarations d'intérêts : jamais supprimées, closes à une date (CCG-75).
CREATE TABLE IF NOT EXISTS public.ent_cg_declaration_interet (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    declarant_nom TEXT NOT NULL CHECK (length(btrim(declarant_nom)) BETWEEN 1 AND 120),
    qualite TEXT NOT NULL CHECK (qualite IN ('administrateur', 'dirigeant', 'autre')),
    fournisseur_id UUID,
    nature TEXT NOT NULL CHECK (length(btrim(nature)) BETWEEN 1 AND 300),
    debut DATE NOT NULL,
    fin DATE,
    saisi_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_declaration_interet_dates_chk CHECK (fin IS NULL OR fin >= debut),
    CONSTRAINT ent_cg_declaration_interet_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_declaration_interet_fournisseur_fk FOREIGN KEY (etablissement_id, fournisseur_id)
        REFERENCES public.ent_cg_fournisseur (etablissement_id, id) ON DELETE RESTRICT
);

-- Chaîne de suppléance : ordre dans lequel les valideurs sont sollicités.
CREATE TABLE IF NOT EXISTS public.ent_cg_suppleant (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    rang SMALLINT NOT NULL CHECK (rang BETWEEN 1 AND 20),
    user_id UUID NOT NULL REFERENCES public.ent_user (id),
    pose_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_suppleant_rang_uq UNIQUE (etablissement_id, entite_id, rang),
    CONSTRAINT ent_cg_suppleant_user_uq UNIQUE (etablissement_id, entite_id, user_id),
    CONSTRAINT ent_cg_suppleant_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT
);

-- Reprise attestée : remplace le contre-appel pour un IBAN payé sans incident par l'outil d'origine.
CREATE TABLE IF NOT EXISTS public.ent_cg_iban_attestation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    banque_id UUID NOT NULL,
    dernier_paiement_le DATE NOT NULL,
    outil_origine TEXT NOT NULL CHECK (length(btrim(outil_origine)) BETWEEN 1 AND 80),
    atteste_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_iban_attestation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_iban_attestation_uq UNIQUE (etablissement_id, banque_id),
    CONSTRAINT ent_cg_iban_attestation_banque_fk FOREIGN KEY (etablissement_id, banque_id)
        REFERENCES public.ent_cg_fournisseur_banque (etablissement_id, id) ON DELETE RESTRICT
);
DROP TRIGGER IF EXISTS ent_cg_iban_attestation_ajout_seul ON public.ent_cg_iban_attestation;
CREATE TRIGGER ent_cg_iban_attestation_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_iban_attestation
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_ajout_seul();

ALTER TABLE public.ent_cg_fournisseur_banque ADD COLUMN IF NOT EXISTS attestation_id UUID;
ALTER TABLE public.ent_cg_fournisseur_banque DROP CONSTRAINT IF EXISTS ent_cg_fournisseur_banque_valide_chk;
ALTER TABLE public.ent_cg_fournisseur_banque ADD CONSTRAINT ent_cg_fournisseur_banque_valide_chk CHECK (
    etat <> 'valide' OR ((contre_appel_numero IS NOT NULL OR attestation_id IS NOT NULL) AND decide_par_user_id IS NOT NULL
                         AND decide_le IS NOT NULL AND carence_fin IS NOT NULL AND decide_par_user_id <> propose_par_user_id));

SELECT ent_rls_poser(ARRAY['ent_cg_collision_levee', 'ent_cg_declaration_interet', 'ent_cg_suppleant', 'ent_cg_iban_attestation']);

DO $$
DECLARE
    v_def TEXT;
    v_actions TEXT[];
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO v_def FROM pg_constraint c
     WHERE c.conrelid = 'public.ent_cg_geste'::regclass AND c.conname = 'ent_cg_geste_action_check';
    SELECT COALESCE(array_agg(DISTINCT m[1]), ARRAY[]::TEXT[]) INTO v_actions
      FROM regexp_matches(COALESCE(v_def, ''), '([a-z][a-z0-9]*_[a-z_0-9]+)', 'g') AS m;
    v_actions := v_actions || ARRAY['collision_levee_proposee', 'collision_levee_confirmee', 'interet_declare', 'interet_clos', 'suppleance_definie', 'iban_fournisseur_atteste'];
    ALTER TABLE public.ent_cg_geste DROP CONSTRAINT IF EXISTS ent_cg_geste_action_check;
    EXECUTE format('ALTER TABLE public.ent_cg_geste ADD CONSTRAINT ent_cg_geste_action_check CHECK (action = ANY (%L::text[]))',
                   (SELECT array_agg(DISTINCT a) FROM unnest(v_actions) AS a));
END
$$;
