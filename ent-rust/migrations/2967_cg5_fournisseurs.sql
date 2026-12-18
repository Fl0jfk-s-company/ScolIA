-- 2967 — Socle 48 (comptabilité), lot CG5 : fournisseurs (`48_COMPTABILITE.md` §12, R-CG23, R-CG26, R-CG47). Réglages des achats,
-- catégories d'achat (compte de charge par défaut), fiche fournisseur (un tiers « fournisseur » du moteur d'écritures), contacts,
-- coordonnées bancaires (IBAN, BIC et titulaire **chiffrés** ; empreinte HMAC pour comparer sans déchiffrer ; masque pour l'affichage),
-- vigilance (attestations à échéance). Un IBAN se propose, se contre-appelle à un numéro déjà connu et se valide par une AUTRE personne ;
-- il ne sert à payer qu'après la carence. Montants en centimes, aucune colonne JSON ni tableau (D-036). Additive et rejouable.

-- ───────────────────────── 1. Réglages des achats (une ligne par entité) ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_achat_parametre (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    -- S-4808 : au-delà, deux devis.
    seuil_devis_centimes BIGINT NOT NULL DEFAULT 150000 CHECK (seuil_devis_centimes > 0),
    -- S-4809 : au-delà, la direction valide (demande, bon à payer).
    seuil_direction_centimes BIGINT NOT NULL DEFAULT 500000 CHECK (seuil_direction_centimes > 0),
    -- S-4810 / S-4811 : tolérance d'écart de prix ou de montant (le plus grand des deux seuils s'applique).
    tolerance_ecart_centimes BIGINT NOT NULL DEFAULT 500 CHECK (tolerance_ecart_centimes >= 0),
    tolerance_ecart_pct_bp INTEGER NOT NULL DEFAULT 200 CHECK (tolerance_ecart_pct_bp BETWEEN 0 AND 5000),
    -- S-4816 : carence entre la validation d'un IBAN et son premier paiement.
    carence_iban_jours INTEGER NOT NULL DEFAULT 5 CHECK (carence_iban_jours BETWEEN 0 AND 60),
    -- Règlement à 30 jours par défaut quand ni la facture ni le fournisseur n'en disent plus.
    delai_reglement_defaut_jours INTEGER NOT NULL DEFAULT 30 CHECK (delai_reglement_defaut_jours BETWEEN 0 AND 120),
    -- S-4813 : une proposition de lot reprend les factures à échéance dans les N jours.
    horizon_lot_jours INTEGER NOT NULL DEFAULT 15 CHECK (horizon_lot_jours BETWEEN 0 AND 90),
    -- S-4814 : au-delà de ce total, un lot se valide à deux personnes.
    seuil_lot_double_centimes BIGINT NOT NULL DEFAULT 1000000 CHECK (seuil_lot_double_centimes > 0),
    maj_par_user_id UUID REFERENCES public.ent_user (id),
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_achat_parametre_pk PRIMARY KEY (etablissement_id, entite_id),
    CONSTRAINT ent_cg_achat_parametre_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT
);

-- ───────────────────────── 2. Catégories d'achat ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_categorie_achat (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    code TEXT NOT NULL CHECK (code ~ '^[A-Z0-9_]{2,20}$'),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 120),
    compte_id UUID NOT NULL,
    actif BOOLEAN NOT NULL DEFAULT true,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_categorie_achat_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_categorie_achat_code_uq UNIQUE (etablissement_id, entite_id, code),
    CONSTRAINT ent_cg_categorie_achat_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_categorie_achat_compte_fk FOREIGN KEY (etablissement_id, compte_id)
        REFERENCES public.ent_cg_compte (etablissement_id, id) ON DELETE RESTRICT
);

-- ───────────────────────── 3. Fournisseurs ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_fournisseur (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    tiers_id UUID NOT NULL,
    numero TEXT NOT NULL CHECK (numero ~ '^F[0-9]{6}$'),
    raison_sociale TEXT NOT NULL CHECK (length(btrim(raison_sociale)) BETWEEN 1 AND 160),
    -- Forme canonique pour la détection des doublons (minuscules, sans espace ni ponctuation).
    nom_normalise TEXT NOT NULL CHECK (length(nom_normalise) BETWEEN 1 AND 160),
    siren TEXT CHECK (siren IS NULL OR siren ~ '^[0-9]{9}$'),
    siret TEXT CHECK (siret IS NULL OR siret ~ '^[0-9]{14}$'),
    tva_intracom TEXT CHECK (tva_intracom IS NULL OR tva_intracom ~ '^[A-Z]{2}[A-Z0-9]{2,12}$'),
    adresse TEXT CHECK (adresse IS NULL OR length(btrim(adresse)) BETWEEN 1 AND 200),
    code_postal TEXT CHECK (code_postal IS NULL OR length(btrim(code_postal)) BETWEEN 1 AND 12),
    ville TEXT CHECK (ville IS NULL OR length(btrim(ville)) BETWEEN 1 AND 80),
    pays TEXT NOT NULL DEFAULT 'FR' CHECK (pays ~ '^[A-Z]{2}$'),
    courriel TEXT CHECK (courriel IS NULL OR (length(courriel) <= 160 AND courriel ~ '^[^@\s]+@[^@\s]+\.[^@\s]+$')),
    telephone TEXT CHECK (telephone IS NULL OR telephone ~ '^\+?[0-9]{6,15}$'),
    -- Conditions de règlement par défaut : N jours, éventuellement fin de mois.
    delai_reglement_jours INTEGER NOT NULL DEFAULT 30 CHECK (delai_reglement_jours BETWEEN 0 AND 120),
    fin_de_mois BOOLEAN NOT NULL DEFAULT false,
    categorie_id UUID,
    etat TEXT NOT NULL DEFAULT 'actif' CHECK (etat IN ('actif', 'bloque', 'archive', 'fusionne')),
    bloque_motif TEXT CHECK (bloque_motif IS NULL OR length(btrim(bloque_motif)) BETWEEN 1 AND 300),
    bloque_par_user_id UUID REFERENCES public.ent_user (id),
    bloque_le TIMESTAMPTZ,
    fusionne_dans_id UUID,
    fusionne_le TIMESTAMPTZ,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_fournisseur_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_fournisseur_numero_uq UNIQUE (etablissement_id, entite_id, numero),
    CONSTRAINT ent_cg_fournisseur_tiers_uq UNIQUE (etablissement_id, tiers_id),
    CONSTRAINT ent_cg_fournisseur_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_fournisseur_tiers_fk FOREIGN KEY (etablissement_id, tiers_id)
        REFERENCES public.ent_cg_tiers (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_fournisseur_categorie_fk FOREIGN KEY (etablissement_id, categorie_id)
        REFERENCES public.ent_cg_categorie_achat (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_fournisseur_fusion_fk FOREIGN KEY (etablissement_id, fusionne_dans_id)
        REFERENCES public.ent_cg_fournisseur (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_fournisseur_bloque_chk CHECK ((etat = 'bloque') = (bloque_motif IS NOT NULL)),
    CONSTRAINT ent_cg_fournisseur_fusion_chk CHECK ((etat = 'fusionne') = (fusionne_dans_id IS NOT NULL AND fusionne_le IS NOT NULL)),
    CONSTRAINT ent_cg_fournisseur_fusion_soi_chk CHECK (fusionne_dans_id IS NULL OR fusionne_dans_id <> id)
);
CREATE INDEX IF NOT EXISTS ent_cg_fournisseur_siren_idx ON public.ent_cg_fournisseur (etablissement_id, siren) WHERE siren IS NOT NULL;
CREATE INDEX IF NOT EXISTS ent_cg_fournisseur_nom_idx ON public.ent_cg_fournisseur (etablissement_id, nom_normalise);

-- Un fournisseur ne se supprime jamais (R-CG19) ; un fournisseur fusionné ne revient pas ; son tiers ne change pas.
CREATE OR REPLACE FUNCTION public.ent_trg_cg_fournisseur_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'fournisseur : jamais supprimé (archiver, bloquer ou fusionner)';
    END IF;
    IF NEW.tiers_id <> OLD.tiers_id OR NEW.numero <> OLD.numero OR NEW.entite_id <> OLD.entite_id THEN
        RAISE EXCEPTION 'fournisseur : numéro et tiers ne changent pas';
    END IF;
    IF OLD.etat = 'fusionne' AND NEW.etat <> 'fusionne' THEN
        RAISE EXCEPTION 'fournisseur : une fusion est définitive';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_fournisseur_garde ON public.ent_cg_fournisseur;
CREATE TRIGGER ent_cg_fournisseur_garde BEFORE UPDATE OR DELETE ON public.ent_cg_fournisseur
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_fournisseur_garde();

-- ───────────────────────── 4. Contacts ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_fournisseur_contact (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fournisseur_id UUID NOT NULL,
    nom TEXT NOT NULL CHECK (length(btrim(nom)) BETWEEN 1 AND 120),
    fonction TEXT CHECK (fonction IS NULL OR length(btrim(fonction)) BETWEEN 1 AND 80),
    courriel TEXT CHECK (courriel IS NULL OR (length(courriel) <= 160 AND courriel ~ '^[^@\s]+@[^@\s]+\.[^@\s]+$')),
    telephone TEXT CHECK (telephone IS NULL OR telephone ~ '^\+?[0-9]{6,15}$'),
    principal BOOLEAN NOT NULL DEFAULT false,
    actif BOOLEAN NOT NULL DEFAULT true,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_fournisseur_contact_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_fournisseur_contact_fk FOREIGN KEY (etablissement_id, fournisseur_id)
        REFERENCES public.ent_cg_fournisseur (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_fournisseur_contact_joignable_chk CHECK (courriel IS NOT NULL OR telephone IS NOT NULL)
);
CREATE INDEX IF NOT EXISTS ent_cg_fournisseur_contact_idx ON public.ent_cg_fournisseur_contact (etablissement_id, fournisseur_id);

-- ───────────────────────── 5. Coordonnées bancaires (R-CG26, R-CG47) ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_fournisseur_banque (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fournisseur_id UUID NOT NULL,
    iban_chiffre TEXT NOT NULL CHECK (iban_chiffre LIKE 'enc:v1:%'),
    bic_chiffre TEXT CHECK (bic_chiffre IS NULL OR bic_chiffre LIKE 'enc:v1:%'),
    titulaire_chiffre TEXT NOT NULL CHECK (titulaire_chiffre LIKE 'enc:v1:%'),
    iban_masque TEXT NOT NULL CHECK (length(iban_masque) BETWEEN 4 AND 40),
    iban_empreinte TEXT NOT NULL CHECK (iban_empreinte ~ '^[0-9a-f]{64}$'),
    etat TEXT NOT NULL DEFAULT 'en_attente' CHECK (etat IN ('en_attente', 'valide', 'refuse', 'remplace')),
    rib_reference TEXT CHECK (rib_reference IS NULL OR length(btrim(rib_reference)) BETWEEN 1 AND 160),
    propose_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    propose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- Contre-appel à un numéro DÉJÀ CONNU (celui d'un contact enregistré avant la proposition), consigné (qui, quand, quel numéro).
    contre_appel_numero TEXT CHECK (contre_appel_numero IS NULL OR contre_appel_numero ~ '^\+?[0-9]{6,15}$'),
    contre_appel_le TIMESTAMPTZ,
    contre_appel_par_user_id UUID REFERENCES public.ent_user (id),
    contre_appel_note TEXT CHECK (contre_appel_note IS NULL OR length(btrim(contre_appel_note)) BETWEEN 1 AND 300),
    decide_par_user_id UUID REFERENCES public.ent_user (id),
    decide_le TIMESTAMPTZ,
    motif_decision TEXT CHECK (motif_decision IS NULL OR length(btrim(motif_decision)) BETWEEN 1 AND 300),
    carence_fin DATE,
    CONSTRAINT ent_cg_fournisseur_banque_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_fournisseur_banque_fk FOREIGN KEY (etablissement_id, fournisseur_id)
        REFERENCES public.ent_cg_fournisseur (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_fournisseur_banque_contre_appel_chk CHECK (
        (contre_appel_numero IS NULL) = (contre_appel_le IS NULL AND contre_appel_par_user_id IS NULL)
        AND (contre_appel_numero IS NULL) = (contre_appel_le IS NULL)),
    CONSTRAINT ent_cg_fournisseur_banque_valide_chk CHECK (
        etat <> 'valide' OR (contre_appel_numero IS NOT NULL AND decide_par_user_id IS NOT NULL AND decide_le IS NOT NULL
                             AND carence_fin IS NOT NULL AND decide_par_user_id <> propose_par_user_id))
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_cg_fournisseur_banque_valide_uq ON public.ent_cg_fournisseur_banque (etablissement_id, fournisseur_id)
    WHERE etat = 'valide';
CREATE UNIQUE INDEX IF NOT EXISTS ent_cg_fournisseur_banque_attente_uq ON public.ent_cg_fournisseur_banque (etablissement_id, fournisseur_id)
    WHERE etat = 'en_attente';
CREATE INDEX IF NOT EXISTS ent_cg_fournisseur_banque_empreinte_idx ON public.ent_cg_fournisseur_banque (etablissement_id, iban_empreinte);

-- L'IBAN d'une ligne ne change jamais ; une ligne se décide une fois ; rien ne se supprime.
CREATE OR REPLACE FUNCTION public.ent_trg_cg_fournisseur_banque_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'coordonnées bancaires : jamais supprimées (état daté)';
    END IF;
    IF NEW.iban_chiffre <> OLD.iban_chiffre OR NEW.iban_empreinte <> OLD.iban_empreinte OR NEW.iban_masque <> OLD.iban_masque
       OR NEW.fournisseur_id <> OLD.fournisseur_id OR NEW.propose_par_user_id <> OLD.propose_par_user_id
       OR NEW.titulaire_chiffre <> OLD.titulaire_chiffre OR NEW.bic_chiffre IS DISTINCT FROM OLD.bic_chiffre THEN
        RAISE EXCEPTION 'coordonnées bancaires : IBAN, titulaire et auteur de la proposition ne changent pas';
    END IF;
    IF OLD.etat IN ('refuse', 'remplace') AND NEW.etat <> OLD.etat THEN
        RAISE EXCEPTION 'coordonnées bancaires : état % définitif', OLD.etat;
    END IF;
    IF OLD.etat = 'valide' AND NEW.etat NOT IN ('valide', 'remplace') THEN
        RAISE EXCEPTION 'coordonnées bancaires : une ligne validée se remplace seulement';
    END IF;
    IF OLD.etat = 'valide' AND NEW.etat = 'valide' AND (NEW.decide_par_user_id IS DISTINCT FROM OLD.decide_par_user_id
        OR NEW.carence_fin IS DISTINCT FROM OLD.carence_fin OR NEW.contre_appel_numero IS DISTINCT FROM OLD.contre_appel_numero) THEN
        RAISE EXCEPTION 'coordonnées bancaires : décision figée';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_fournisseur_banque_garde ON public.ent_cg_fournisseur_banque;
CREATE TRIGGER ent_cg_fournisseur_banque_garde BEFORE UPDATE OR DELETE ON public.ent_cg_fournisseur_banque
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_fournisseur_banque_garde();

-- ───────────────────────── 6. Vigilance ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_fournisseur_vigilance (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fournisseur_id UUID NOT NULL,
    type TEXT NOT NULL CHECK (type IN ('urssaf', 'fiscale', 'kbis', 'assurance', 'autre')),
    emise_le DATE NOT NULL,
    echeance DATE NOT NULL,
    reference TEXT CHECK (reference IS NULL OR length(btrim(reference)) BETWEEN 1 AND 160),
    saisi_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_fournisseur_vigilance_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_fournisseur_vigilance_fk FOREIGN KEY (etablissement_id, fournisseur_id)
        REFERENCES public.ent_cg_fournisseur (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_fournisseur_vigilance_dates_chk CHECK (echeance >= emise_le)
);
CREATE INDEX IF NOT EXISTS ent_cg_fournisseur_vigilance_idx ON public.ent_cg_fournisseur_vigilance (etablissement_id, fournisseur_id, type, echeance);

SELECT ent_rls_poser(ARRAY['ent_cg_achat_parametre', 'ent_cg_categorie_achat', 'ent_cg_fournisseur', 'ent_cg_fournisseur_contact',
                           'ent_cg_fournisseur_banque', 'ent_cg_fournisseur_vigilance']);

-- Gestes des fournisseurs : liste fermée du journal, relue dans la contrainte courante (les lots voisins y ajoutent les leurs).
DO $$
DECLARE
    v_def TEXT;
    v_actions TEXT[];
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO v_def FROM pg_constraint c
     WHERE c.conrelid = 'public.ent_cg_geste'::regclass AND c.conname = 'ent_cg_geste_action_check';
    SELECT COALESCE(array_agg(DISTINCT m[1]), ARRAY[]::TEXT[]) INTO v_actions
      FROM regexp_matches(COALESCE(v_def, ''), '([a-z][a-z0-9]*_[a-z_0-9]+)', 'g') AS m;
    v_actions := v_actions || ARRAY['achat_parametre_modifie', 'categorie_achat_creee', 'categorie_achat_desactivee', 'fournisseur_cree',
                                    'fournisseur_modifie', 'fournisseur_bloque', 'fournisseur_debloque', 'fournisseur_archive',
                                    'fournisseur_contact_ajoute', 'fournisseur_contact_retire', 'iban_fournisseur_propose',
                                    'iban_fournisseur_contre_appel', 'iban_fournisseur_valide', 'iban_fournisseur_refuse',
                                    'vigilance_fournisseur_saisie', 'fournisseur_fusionne'];
    ALTER TABLE public.ent_cg_geste DROP CONSTRAINT IF EXISTS ent_cg_geste_action_check;
    EXECUTE format('ALTER TABLE public.ent_cg_geste ADD CONSTRAINT ent_cg_geste_action_check CHECK (action = ANY (%L::text[]))',
                   (SELECT array_agg(DISTINCT a) FROM unnest(v_actions) AS a));
END
$$;
