-- 8127 — Socle 48, lots CG7a et CG7b (compléments) : réglages des paiements (S-4825, S-4827, S-4828), avis de paiement au
-- fournisseur (CGA-324), revue mensuelle a posteriori (CGA-305), montant d'origine d'une dépense en devise (CGA-320, R-CG52).

CREATE TABLE IF NOT EXISTS public.ent_cg_paiement_reglage (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    structure_reduite BOOLEAN NOT NULL DEFAULT false,
    avis_paiement BOOLEAN NOT NULL DEFAULT true,
    delai_suppleance_heures INTEGER NOT NULL DEFAULT 24 CHECK (delai_suppleance_heures BETWEEN 1 AND 720),
    maj_par_user_id UUID REFERENCES public.ent_user (id),
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_paiement_reglage_pk PRIMARY KEY (etablissement_id, entite_id),
    CONSTRAINT ent_cg_paiement_reglage_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_cg_avis_paiement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lot_id UUID NOT NULL,
    fournisseur_id UUID NOT NULL,
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0),
    -- Sans adresse connue : l'avis est noté « non envoyé », à remettre autrement.
    envoye BOOLEAN NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_avis_paiement_uq UNIQUE (etablissement_id, lot_id, fournisseur_id),
    CONSTRAINT ent_cg_avis_paiement_lot_fk FOREIGN KEY (etablissement_id, lot_id)
        REFERENCES public.ent_cg_lot_paiement (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_avis_paiement_fournisseur_fk FOREIGN KEY (etablissement_id, fournisseur_id)
        REFERENCES public.ent_cg_fournisseur (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_cg_revue_mensuelle (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    mois DATE NOT NULL CHECK (EXTRACT(DAY FROM mois) = 1),
    nb_lots INTEGER NOT NULL CHECK (nb_lots >= 0),
    total_centimes BIGINT NOT NULL CHECK (total_centimes >= 0),
    empreinte TEXT NOT NULL CHECK (empreinte ~ '^[0-9a-f]{64}$'),
    observations TEXT CHECK (observations IS NULL OR length(btrim(observations)) BETWEEN 1 AND 1000),
    signee_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_revue_mensuelle_uq UNIQUE (etablissement_id, entite_id, mois),
    CONSTRAINT ent_cg_revue_mensuelle_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT
);
DROP TRIGGER IF EXISTS ent_cg_revue_mensuelle_ajout_seul ON public.ent_cg_revue_mensuelle;
CREATE TRIGGER ent_cg_revue_mensuelle_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_revue_mensuelle
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_ajout_seul();

CREATE TABLE IF NOT EXISTS public.ent_cg_montant_devise (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    objet_type TEXT NOT NULL CHECK (objet_type IN ('regie_depense', 'regie_avance', 'note_frais_ligne')),
    objet_id UUID NOT NULL,
    devise TEXT NOT NULL CHECK (devise ~ '^[A-Z]{3}$' AND devise <> 'EUR'),
    montant_origine_centimes BIGINT NOT NULL CHECK (montant_origine_centimes > 0),
    montant_eur_centimes BIGINT NOT NULL CHECK (montant_eur_centimes > 0),
    -- Euros pour une unité de la devise, en millionièmes.
    taux_millionieme BIGINT NOT NULL CHECK (taux_millionieme > 0),
    source_taux TEXT NOT NULL CHECK (length(btrim(source_taux)) BETWEEN 1 AND 120),
    saisi_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_montant_devise_uq UNIQUE (etablissement_id, objet_type, objet_id)
);

SELECT ent_rls_poser(ARRAY['ent_cg_paiement_reglage', 'ent_cg_avis_paiement', 'ent_cg_revue_mensuelle', 'ent_cg_montant_devise']);

DO $$
DECLARE
    v_def TEXT;
    v_actions TEXT[];
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO v_def FROM pg_constraint c
     WHERE c.conrelid = 'public.ent_cg_geste'::regclass AND c.conname = 'ent_cg_geste_action_check';
    SELECT COALESCE(array_agg(DISTINCT m[1]), ARRAY[]::TEXT[]) INTO v_actions
      FROM regexp_matches(COALESCE(v_def, ''), '([a-z][a-z0-9]*_[a-z_0-9]+)', 'g') AS m;
    v_actions := v_actions || ARRAY['paiement_reglage_modifie', 'revue_mensuelle_signee', 'montant_devise_saisi', 'suppleant_sollicite'];
    ALTER TABLE public.ent_cg_geste DROP CONSTRAINT IF EXISTS ent_cg_geste_action_check;
    EXECUTE format('ALTER TABLE public.ent_cg_geste ADD CONSTRAINT ent_cg_geste_action_check CHECK (action = ANY (%L::text[]))',
                   (SELECT array_agg(DISTINCT a) FROM unnest(v_actions) AS a));
END
$$;
