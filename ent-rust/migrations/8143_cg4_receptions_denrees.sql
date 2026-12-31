-- CG4 (socle 48) : colis reçus à l'accueil (réception en deux temps, colis non identifié), alerte de facture attendue, marché de
-- denrées (produits et mercuriale).

ALTER TABLE public.ent_cg_entite ADD COLUMN IF NOT EXISTS facture_attendue_jours INTEGER NOT NULL DEFAULT 15
    CHECK (facture_attendue_jours BETWEEN 1 AND 180);

CREATE TABLE IF NOT EXISTS public.ent_cg_colis (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    transporteur TEXT CHECK (transporteur IS NULL OR length(btrim(transporteur)) BETWEEN 1 AND 120),
    description TEXT NOT NULL CHECK (length(btrim(description)) BETWEEN 1 AND 300),
    commande_id UUID,
    etat TEXT NOT NULL CHECK (etat IN ('a_identifier', 'a_controler', 'controle', 'retourne')),
    recu_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    recu_le TIMESTAMPTZ NOT NULL,
    clos_le TIMESTAMPTZ,
    CONSTRAINT ent_cg_colis_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_colis_commande_chk CHECK (etat <> 'a_identifier' OR commande_id IS NULL),
    CONSTRAINT ent_cg_colis_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_colis_commande_fk FOREIGN KEY (etablissement_id, commande_id)
        REFERENCES public.ent_cg_commande (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_cg_colis_etat_idx ON public.ent_cg_colis (etablissement_id, etat, recu_le);

CREATE TABLE IF NOT EXISTS public.ent_cg_denree_produit (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    fournisseur_id UUID NOT NULL,
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 160),
    unite TEXT NOT NULL CHECK (length(btrim(unite)) BETWEEN 1 AND 30),
    compte_numero TEXT NOT NULL CHECK (compte_numero ~ '^6[0-9]{1,9}$'),
    actif BOOLEAN NOT NULL DEFAULT true,
    cree_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_cg_denree_produit_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_denree_produit_uq UNIQUE (etablissement_id, fournisseur_id, libelle),
    CONSTRAINT ent_cg_denree_produit_fournisseur_fk FOREIGN KEY (etablissement_id, fournisseur_id)
        REFERENCES public.ent_cg_fournisseur (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_denree_produit_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT
);

-- Mercuriale : un prix vaut à partir de sa date ; un nouveau prix s'ajoute, rien ne se réécrit.
CREATE TABLE IF NOT EXISTS public.ent_cg_denree_prix (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    produit_id UUID NOT NULL,
    du DATE NOT NULL,
    pu_ht_centimes BIGINT NOT NULL CHECK (pu_ht_centimes BETWEEN 1 AND 100000000),
    tva_bp INTEGER NOT NULL CHECK (tva_bp BETWEEN 0 AND 3000),
    saisi_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    saisi_le TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (etablissement_id, produit_id, du),
    CONSTRAINT ent_cg_denree_prix_produit_fk FOREIGN KEY (etablissement_id, produit_id)
        REFERENCES public.ent_cg_denree_produit (etablissement_id, id) ON DELETE RESTRICT
);
DROP TRIGGER IF EXISTS ent_cg_denree_prix_ajout_seul ON public.ent_cg_denree_prix;
CREATE TRIGGER ent_cg_denree_prix_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_denree_prix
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
    v_actions := v_actions || ARRAY['colis_recu', 'colis_traite', 'denree_produit', 'denree_prix', 'reglages_reception'];
    ALTER TABLE public.ent_cg_geste DROP CONSTRAINT IF EXISTS ent_cg_geste_action_check;
    EXECUTE format('ALTER TABLE public.ent_cg_geste ADD CONSTRAINT ent_cg_geste_action_check CHECK (action = ANY (%L::text[]))',
                   (SELECT array_agg(DISTINCT a) FROM unnest(v_actions) AS a));
END
$$;

SELECT ent_rls_poser(ARRAY['ent_cg_colis', 'ent_cg_denree_produit', 'ent_cg_denree_prix']);
