-- 2971 — Socle 48 (comptabilité), lot CG6 : factures fournisseurs (`48_COMPTABILITE.md` §11.4, R-CG13, R-CG23, R-CG25, R-CG26). Facture ou
-- avoir, lignes figées, rapprochement à trois voies (commande, réception, facture), doublon et IBAN imprimé différent bloquants, litige,
-- bon à payer par le comptable puis par la direction au-delà du seuil. Une facture au bon à payer final naît écriture d'achat validée,
-- une et une seule. Montants en centimes, aucune colonne JSON ni tableau (D-036). Additive et rejouable.

-- Fusion de fournisseurs : un fournisseur fusionné peut voir ses commandes, contrats et factures rattachés à celui qui l'absorbe,
-- et à nul autre changement de fournisseur.
CREATE OR REPLACE FUNCTION public.ent_cg_fusion_autorisee(p_etab UUID, p_ancien UUID, p_nouveau UUID) RETURNS BOOLEAN AS $$
    SELECT EXISTS (SELECT 1 FROM public.ent_cg_fournisseur f WHERE f.etablissement_id = p_etab AND f.id = p_ancien AND f.etat = 'fusionne'
                      AND f.fusionne_dans_id = p_nouveau);
$$ LANGUAGE sql STABLE SET search_path = pg_catalog, public, pg_temp;

CREATE OR REPLACE FUNCTION public.ent_trg_cg_commande_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'commande : jamais supprimée (annulée avec motif)';
    END IF;
    IF NEW.numero <> OLD.numero OR NEW.entite_id <> OLD.entite_id
       OR (NEW.fournisseur_id <> OLD.fournisseur_id AND NOT public.ent_cg_fusion_autorisee(OLD.etablissement_id, OLD.fournisseur_id, NEW.fournisseur_id))
       OR NEW.total_ht_centimes <> OLD.total_ht_centimes OR NEW.total_tva_centimes <> OLD.total_tva_centimes THEN
        RAISE EXCEPTION 'commande : numéro, fournisseur et montants ne changent pas';
    END IF;
    IF OLD.etat IN ('close', 'annulee') AND NEW.etat <> OLD.etat THEN
        RAISE EXCEPTION 'commande : état % définitif', OLD.etat;
    END IF;
    IF NOT (NEW.etat = OLD.etat
         OR (OLD.etat = 'emise' AND NEW.etat IN ('partielle', 'recue', 'close', 'annulee'))
         OR (OLD.etat = 'partielle' AND NEW.etat IN ('recue', 'close'))
         OR (OLD.etat = 'recue' AND NEW.etat IN ('partielle', 'close'))) THEN
        RAISE EXCEPTION 'commande : transition % vers % refusée', OLD.etat, NEW.etat;
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

CREATE OR REPLACE FUNCTION public.ent_trg_cg_contrat_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'contrat : jamais supprimé (résilié avec motif)';
    END IF;
    IF NEW.numero <> OLD.numero OR NEW.montant_echeance_ht_centimes <> OLD.montant_echeance_ht_centimes
       OR (NEW.fournisseur_id <> OLD.fournisseur_id AND NOT public.ent_cg_fusion_autorisee(OLD.etablissement_id, OLD.fournisseur_id, NEW.fournisseur_id))
       OR NEW.date_debut <> OLD.date_debut OR NEW.date_fin <> OLD.date_fin OR NEW.compte_id <> OLD.compte_id OR NEW.periodicite <> OLD.periodicite THEN
        RAISE EXCEPTION 'contrat : conditions figées (résilier puis ouvrir un nouveau contrat)';
    END IF;
    IF OLD.etat = 'resilie' AND NEW.etat <> 'resilie' THEN
        RAISE EXCEPTION 'contrat : résiliation définitive';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

CREATE TABLE IF NOT EXISTS public.ent_cg_facture_fournisseur (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    numero TEXT NOT NULL CHECK (numero ~ '^(FF|AVF)-[0-9]{4}-[0-9]{5,}$'),
    nature TEXT NOT NULL DEFAULT 'facture' CHECK (nature IN ('facture', 'avoir')),
    facture_origine_id UUID,
    fournisseur_id UUID NOT NULL,
    commande_id UUID,
    contrat_id UUID,
    -- Numéro porté par le document du fournisseur et sa forme canonique (détection des doublons, R-CG25).
    reference_fournisseur TEXT NOT NULL CHECK (length(btrim(reference_fournisseur)) BETWEEN 1 AND 80),
    reference_normalisee TEXT NOT NULL CHECK (length(reference_normalisee) BETWEEN 1 AND 80),
    date_facture DATE NOT NULL,
    date_echeance DATE NOT NULL,
    total_ht_centimes BIGINT NOT NULL CHECK (total_ht_centimes > 0),
    total_tva_centimes BIGINT NOT NULL CHECK (total_tva_centimes >= 0),
    total_ttc_centimes BIGINT NOT NULL CHECK (total_ttc_centimes > 0),
    -- IBAN imprimé sur le document : masque et empreinte seulement ; il ne sert JAMAIS à payer (R-CG26).
    iban_imprime_masque TEXT CHECK (iban_imprime_masque IS NULL OR length(iban_imprime_masque) BETWEEN 4 AND 40),
    iban_imprime_empreinte TEXT CHECK (iban_imprime_empreinte IS NULL OR length(iban_imprime_empreinte) BETWEEN 16 AND 128),
    piece_reference TEXT CHECK (piece_reference IS NULL OR length(btrim(piece_reference)) BETWEEN 1 AND 160),
    etat TEXT NOT NULL CHECK (etat IN ('a_rapprocher', 'rapprochee', 'bloquee', 'litige', 'bon_a_payer_1', 'bon_a_payer', 'payee', 'annulee')),
    etat_avant_litige TEXT CHECK (etat_avant_litige IS NULL OR etat_avant_litige IN ('a_rapprocher', 'rapprochee', 'bloquee', 'bon_a_payer_1')),
    blocage_motif TEXT CHECK (blocage_motif IS NULL OR blocage_motif IN ('doublon', 'iban_different')),
    blocage_detail TEXT CHECK (blocage_detail IS NULL OR length(btrim(blocage_detail)) BETWEEN 1 AND 300),
    niveau_bap TEXT NOT NULL DEFAULT 'comptable' CHECK (niveau_bap IN ('comptable', 'direction')),
    depose_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    depose_le TIMESTAMPTZ NOT NULL,
    bap_1_par_user_id UUID REFERENCES public.ent_user (id),
    bap_1_le TIMESTAMPTZ,
    bap_2_par_user_id UUID REFERENCES public.ent_user (id),
    bap_2_le TIMESTAMPTZ,
    ecriture_id UUID,
    ecriture_immo_id UUID,
    annulee_motif TEXT CHECK (annulee_motif IS NULL OR length(btrim(annulee_motif)) BETWEEN 1 AND 300),
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_facture_fournisseur_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_facture_fournisseur_numero_uq UNIQUE (etablissement_id, entite_id, numero),
    CONSTRAINT ent_cg_facture_fournisseur_total_chk CHECK (total_ttc_centimes = total_ht_centimes + total_tva_centimes),
    CONSTRAINT ent_cg_facture_fournisseur_echeance_chk CHECK (date_echeance >= date_facture),
    CONSTRAINT ent_cg_facture_fournisseur_origine_chk CHECK (nature = 'avoir' OR facture_origine_id IS NULL),
    CONSTRAINT ent_cg_facture_fournisseur_blocage_chk CHECK (etat <> 'bloquee' OR blocage_motif IS NOT NULL),
    CONSTRAINT ent_cg_facture_fournisseur_annulation_chk CHECK ((etat = 'annulee') = (annulee_motif IS NOT NULL)),
    -- R-CG23 : le déposant ne donne pas le bon à payer ; les deux bons à payer sont de deux personnes différentes.
    CONSTRAINT ent_cg_facture_fournisseur_bap_1_chk CHECK (bap_1_par_user_id IS NULL OR bap_1_par_user_id <> depose_par_user_id),
    CONSTRAINT ent_cg_facture_fournisseur_bap_2_chk CHECK (bap_2_par_user_id IS NULL
        OR (bap_2_par_user_id <> depose_par_user_id AND bap_2_par_user_id IS DISTINCT FROM bap_1_par_user_id)),
    CONSTRAINT ent_cg_facture_fournisseur_bap_ordre_chk CHECK (bap_2_par_user_id IS NULL OR bap_1_par_user_id IS NOT NULL),
    CONSTRAINT ent_cg_facture_fournisseur_bap_etat_chk CHECK (etat NOT IN ('bon_a_payer', 'payee') OR (bap_1_par_user_id IS NOT NULL AND ecriture_id IS NOT NULL)),
    CONSTRAINT ent_cg_facture_fournisseur_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_facture_fournisseur_fournisseur_fk FOREIGN KEY (etablissement_id, fournisseur_id)
        REFERENCES public.ent_cg_fournisseur (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_facture_fournisseur_commande_fk FOREIGN KEY (etablissement_id, commande_id)
        REFERENCES public.ent_cg_commande (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_facture_fournisseur_contrat_fk FOREIGN KEY (etablissement_id, contrat_id)
        REFERENCES public.ent_cg_contrat (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_facture_fournisseur_origine_fk FOREIGN KEY (etablissement_id, facture_origine_id)
        REFERENCES public.ent_cg_facture_fournisseur (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_facture_fournisseur_ecriture_fk FOREIGN KEY (etablissement_id, ecriture_id)
        REFERENCES public.ent_cg_ecriture (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_facture_fournisseur_ecriture_immo_fk FOREIGN KEY (etablissement_id, ecriture_immo_id)
        REFERENCES public.ent_cg_ecriture (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_cg_facture_fournisseur_etat_idx ON public.ent_cg_facture_fournisseur (etablissement_id, etat, date_echeance);
CREATE INDEX IF NOT EXISTS ent_cg_facture_fournisseur_ref_idx ON public.ent_cg_facture_fournisseur (etablissement_id, fournisseur_id, reference_normalisee);
CREATE INDEX IF NOT EXISTS ent_cg_facture_fournisseur_commande_idx ON public.ent_cg_facture_fournisseur (etablissement_id, commande_id) WHERE commande_id IS NOT NULL;

-- Une facture ne se supprime jamais (R-CG19) ; ses montants, son fournisseur et sa référence ne changent pas ; ses états suivent le circuit.
-- Après le bon à payer final, plus rien ne change sauf le passage à « payée ».
CREATE OR REPLACE FUNCTION public.ent_trg_cg_facture_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'facture fournisseur : jamais supprimée (annulée avec motif)';
    END IF;
    IF NEW.numero <> OLD.numero OR NEW.nature <> OLD.nature OR NEW.entite_id <> OLD.entite_id
       OR (NEW.fournisseur_id <> OLD.fournisseur_id AND NOT public.ent_cg_fusion_autorisee(OLD.etablissement_id, OLD.fournisseur_id, NEW.fournisseur_id))
       OR NEW.total_ht_centimes <> OLD.total_ht_centimes OR NEW.total_tva_centimes <> OLD.total_tva_centimes OR NEW.total_ttc_centimes <> OLD.total_ttc_centimes
       OR NEW.reference_fournisseur <> OLD.reference_fournisseur OR NEW.date_facture <> OLD.date_facture OR NEW.depose_par_user_id <> OLD.depose_par_user_id THEN
        RAISE EXCEPTION 'facture fournisseur : numéro, fournisseur, montants et références ne changent pas';
    END IF;
    IF OLD.etat IN ('annulee', 'payee') AND NEW.etat <> OLD.etat THEN
        RAISE EXCEPTION 'facture fournisseur : état % définitif', OLD.etat;
    END IF;
    IF NOT (NEW.etat = OLD.etat
         OR (OLD.etat = 'a_rapprocher' AND NEW.etat IN ('rapprochee', 'bloquee', 'litige', 'annulee'))
         OR (OLD.etat = 'rapprochee' AND NEW.etat IN ('a_rapprocher', 'litige', 'bon_a_payer_1', 'bon_a_payer', 'annulee'))
         OR (OLD.etat = 'bloquee' AND NEW.etat IN ('a_rapprocher', 'rapprochee', 'litige', 'annulee'))
         OR (OLD.etat = 'litige' AND NEW.etat IN ('a_rapprocher', 'rapprochee', 'bloquee', 'bon_a_payer_1', 'annulee'))
         OR (OLD.etat = 'bon_a_payer_1' AND NEW.etat IN ('bon_a_payer', 'litige', 'annulee'))
         OR (OLD.etat = 'bon_a_payer' AND NEW.etat = 'payee')) THEN
        RAISE EXCEPTION 'facture fournisseur : transition % vers % refusée', OLD.etat, NEW.etat;
    END IF;
    IF OLD.etat IN ('bon_a_payer', 'payee') AND (NEW.ecriture_id IS DISTINCT FROM OLD.ecriture_id OR NEW.bap_1_par_user_id IS DISTINCT FROM OLD.bap_1_par_user_id
       OR NEW.bap_2_par_user_id IS DISTINCT FROM OLD.bap_2_par_user_id) THEN
        RAISE EXCEPTION 'facture fournisseur : bon à payer et écriture figés';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_facture_garde ON public.ent_cg_facture_fournisseur;
CREATE TRIGGER ent_cg_facture_garde BEFORE UPDATE OR DELETE ON public.ent_cg_facture_fournisseur
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_facture_garde();

-- Lignes de la facture : figées à la saisie (pour corriger, on annule et on ressaisit).
CREATE TABLE IF NOT EXISTS public.ent_cg_facture_fournisseur_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    facture_id UUID NOT NULL,
    ordre SMALLINT NOT NULL CHECK (ordre BETWEEN 1 AND 300),
    designation TEXT NOT NULL CHECK (length(btrim(designation)) BETWEEN 1 AND 200),
    quantite INTEGER NOT NULL CHECK (quantite BETWEEN 1 AND 1000000),
    prix_unitaire_ht_centimes BIGINT NOT NULL CHECK (prix_unitaire_ht_centimes BETWEEN 0 AND 100000000000),
    tva_bp INTEGER NOT NULL CHECK (tva_bp BETWEEN 0 AND 3000),
    total_ht_centimes BIGINT NOT NULL CHECK (total_ht_centimes >= 0),
    total_tva_centimes BIGINT NOT NULL CHECK (total_tva_centimes >= 0),
    compte_id UUID NOT NULL,
    commande_ligne_id UUID,
    CONSTRAINT ent_cg_facture_fournisseur_ligne_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_facture_fournisseur_ligne_ordre_uq UNIQUE (etablissement_id, facture_id, ordre),
    CONSTRAINT ent_cg_facture_fournisseur_ligne_total_chk CHECK (total_ht_centimes = quantite::BIGINT * prix_unitaire_ht_centimes),
    CONSTRAINT ent_cg_facture_fournisseur_ligne_facture_fk FOREIGN KEY (etablissement_id, facture_id)
        REFERENCES public.ent_cg_facture_fournisseur (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_facture_fournisseur_ligne_compte_fk FOREIGN KEY (etablissement_id, compte_id)
        REFERENCES public.ent_cg_compte (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_facture_fournisseur_ligne_commande_ligne_fk FOREIGN KEY (etablissement_id, commande_ligne_id)
        REFERENCES public.ent_cg_commande_ligne (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_cg_facture_fournisseur_ligne_cl_idx ON public.ent_cg_facture_fournisseur_ligne (etablissement_id, commande_ligne_id) WHERE commande_ligne_id IS NOT NULL;
DROP TRIGGER IF EXISTS ent_cg_facture_fournisseur_ligne_ajout_seul ON public.ent_cg_facture_fournisseur_ligne;
CREATE TRIGGER ent_cg_facture_fournisseur_ligne_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_facture_fournisseur_ligne
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_ajout_seul();

-- Rapprochement à trois voies : une ligne par facture, recalculée tant que la facture n'est pas au bon à payer.
CREATE TABLE IF NOT EXISTS public.ent_cg_rapprochement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    facture_id UUID NOT NULL,
    resultat TEXT NOT NULL CHECK (resultat IN ('conforme', 'ecart', 'sans_commande')),
    ecart_prix_centimes BIGINT NOT NULL DEFAULT 0 CHECK (ecart_prix_centimes >= 0),
    lignes_hors_commande INTEGER NOT NULL DEFAULT 0 CHECK (lignes_hors_commande >= 0),
    lignes_non_recues INTEGER NOT NULL DEFAULT 0 CHECK (lignes_non_recues >= 0),
    -- Acceptation d'un écart par un gestionnaire (motif obligatoire) : la facture passe à « rapprochée ».
    accepte_par_user_id UUID REFERENCES public.ent_user (id),
    accepte_le TIMESTAMPTZ,
    accepte_motif TEXT CHECK (accepte_motif IS NULL OR length(btrim(accepte_motif)) BETWEEN 1 AND 300),
    calcule_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_cg_rapprochement_facture_uq UNIQUE (etablissement_id, facture_id),
    CONSTRAINT ent_cg_rapprochement_acceptation_chk CHECK ((accepte_par_user_id IS NULL) = (accepte_motif IS NULL)),
    CONSTRAINT ent_cg_rapprochement_facture_fk FOREIGN KEY (etablissement_id, facture_id)
        REFERENCES public.ent_cg_facture_fournisseur (etablissement_id, id) ON DELETE RESTRICT
);

-- Litiges : motif, avoir attendu, échanges en ajout seul. Une facture en litige sort des échéances payables.
CREATE TABLE IF NOT EXISTS public.ent_cg_litige (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    facture_id UUID NOT NULL,
    motif TEXT NOT NULL CHECK (length(btrim(motif)) BETWEEN 1 AND 500),
    avoir_attendu_centimes BIGINT CHECK (avoir_attendu_centimes IS NULL OR avoir_attendu_centimes > 0),
    ouvert_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    ouvert_le TIMESTAMPTZ NOT NULL,
    clos_par_user_id UUID REFERENCES public.ent_user (id),
    clos_le TIMESTAMPTZ,
    resolution TEXT CHECK (resolution IS NULL OR resolution IN ('avoir', 'accord', 'maintenue')),
    CONSTRAINT ent_cg_litige_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_litige_clos_chk CHECK ((clos_le IS NULL) = (resolution IS NULL) AND (clos_le IS NULL) = (clos_par_user_id IS NULL)),
    CONSTRAINT ent_cg_litige_facture_fk FOREIGN KEY (etablissement_id, facture_id)
        REFERENCES public.ent_cg_facture_fournisseur (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_cg_litige_ouvert_uq ON public.ent_cg_litige (etablissement_id, facture_id) WHERE clos_le IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_cg_litige_echange (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    litige_id UUID NOT NULL,
    auteur_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    le TIMESTAMPTZ NOT NULL,
    message TEXT NOT NULL CHECK (length(btrim(message)) BETWEEN 1 AND 1000),
    CONSTRAINT ent_cg_litige_echange_litige_fk FOREIGN KEY (etablissement_id, litige_id)
        REFERENCES public.ent_cg_litige (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_cg_litige_echange_idx ON public.ent_cg_litige_echange (etablissement_id, litige_id, le);
DROP TRIGGER IF EXISTS ent_cg_litige_echange_ajout_seul ON public.ent_cg_litige_echange;
CREATE TRIGGER ent_cg_litige_echange_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_litige_echange
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_ajout_seul();

-- Décisions de la facture (dépôt, rapprochement, bon à payer, litige, annulation…) en ajout seul.
CREATE TABLE IF NOT EXISTS public.ent_cg_facture_decision (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    facture_id UUID NOT NULL,
    etape TEXT NOT NULL CHECK (etape IN ('depot', 'rapprochement', 'acceptation_ecart', 'deblocage', 'bon_a_payer_1', 'bon_a_payer_2', 'litige', 'fin_litige', 'annulation')),
    par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    le TIMESTAMPTZ NOT NULL,
    motif TEXT CHECK (motif IS NULL OR length(btrim(motif)) BETWEEN 1 AND 500),
    CONSTRAINT ent_cg_facture_decision_facture_fk FOREIGN KEY (etablissement_id, facture_id)
        REFERENCES public.ent_cg_facture_fournisseur (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_cg_facture_decision_idx ON public.ent_cg_facture_decision (etablissement_id, facture_id, le);
DROP TRIGGER IF EXISTS ent_cg_facture_decision_ajout_seul ON public.ent_cg_facture_decision;
CREATE TRIGGER ent_cg_facture_decision_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_facture_decision
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_cg_facture_fournisseur', 'ent_cg_facture_fournisseur_ligne', 'ent_cg_rapprochement', 'ent_cg_litige',
                           'ent_cg_litige_echange', 'ent_cg_facture_decision']);

DO $$
DECLARE
    v_def TEXT;
    v_actions TEXT[];
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO v_def FROM pg_constraint c
     WHERE c.conrelid = 'public.ent_cg_geste'::regclass AND c.conname = 'ent_cg_geste_action_check';
    SELECT COALESCE(array_agg(DISTINCT m[1]), ARRAY[]::TEXT[]) INTO v_actions
      FROM regexp_matches(COALESCE(v_def, ''), '([a-z][a-z0-9]*_[a-z_0-9]+)', 'g') AS m;
    v_actions := v_actions || ARRAY['facture_fournisseur_deposee', 'facture_fournisseur_rapprochee', 'facture_fournisseur_debloquee',
                                    'facture_fournisseur_bon_a_payer', 'facture_fournisseur_annulee', 'litige_ouvert', 'litige_clos'];
    ALTER TABLE public.ent_cg_geste DROP CONSTRAINT IF EXISTS ent_cg_geste_action_check;
    EXECUTE format('ALTER TABLE public.ent_cg_geste ADD CONSTRAINT ent_cg_geste_action_check CHECK (action = ANY (%L::text[]))',
                   (SELECT array_agg(DISTINCT a) FROM unnest(v_actions) AS a));
END
$$;
