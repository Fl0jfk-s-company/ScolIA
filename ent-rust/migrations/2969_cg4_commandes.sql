-- 2969 — Socle 48 (comptabilité), lot CG4a : commandes, engagements budgétaires, contrats (`48_COMPTABILITE.md` §11.2, R-CG16, R-CG17,
-- R-CG19, R-CG23). Une commande naît de demandes validées (ou, en urgence, sans demande avec motif), reçoit un numéro sans trou et
-- engage le budget (TTC quand la TVA n'est pas récupérable). L'engagement se consomme à la facture et se libère à l'annulation ou au
-- solde. Les contrats portent un échéancier ; chaque échéance se commande. Montants en centimes, aucune colonne JSON ni tableau (D-036).
-- Additive et rejouable.

-- ───────────────────────── 1. Contrats et échéancier ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_contrat (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    numero TEXT NOT NULL CHECK (numero ~ '^CT-[0-9]{4}-[0-9]{5,}$'),
    fournisseur_id UUID NOT NULL,
    objet TEXT NOT NULL CHECK (length(btrim(objet)) BETWEEN 1 AND 200),
    compte_id UUID NOT NULL,
    tva_bp INTEGER NOT NULL DEFAULT 2000 CHECK (tva_bp BETWEEN 0 AND 3000),
    periodicite TEXT NOT NULL CHECK (periodicite IN ('mensuelle', 'trimestrielle', 'semestrielle', 'annuelle')),
    montant_echeance_ht_centimes BIGINT NOT NULL CHECK (montant_echeance_ht_centimes BETWEEN 1 AND 100000000000),
    date_debut DATE NOT NULL,
    date_fin DATE NOT NULL,
    reconduction_tacite BOOLEAN NOT NULL DEFAULT false,
    preavis_jours INTEGER NOT NULL DEFAULT 0 CHECK (preavis_jours BETWEEN 0 AND 730),
    etat TEXT NOT NULL DEFAULT 'actif' CHECK (etat IN ('actif', 'resilie')),
    resilie_le TIMESTAMPTZ,
    resilie_motif TEXT CHECK (resilie_motif IS NULL OR length(btrim(resilie_motif)) BETWEEN 1 AND 300),
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_contrat_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_contrat_numero_uq UNIQUE (etablissement_id, entite_id, numero),
    CONSTRAINT ent_cg_contrat_periode_chk CHECK (date_fin >= date_debut AND date_fin <= date_debut + 3660),
    CONSTRAINT ent_cg_contrat_resiliation_chk CHECK ((etat = 'resilie') = (resilie_le IS NOT NULL AND resilie_motif IS NOT NULL)),
    CONSTRAINT ent_cg_contrat_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_contrat_fournisseur_fk FOREIGN KEY (etablissement_id, fournisseur_id)
        REFERENCES public.ent_cg_fournisseur (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_contrat_compte_fk FOREIGN KEY (etablissement_id, compte_id)
        REFERENCES public.ent_cg_compte (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_cg_contrat_fin_idx ON public.ent_cg_contrat (etablissement_id, etat, date_fin);

CREATE TABLE IF NOT EXISTS public.ent_cg_contrat_echeance (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    contrat_id UUID NOT NULL,
    rang INTEGER NOT NULL CHECK (rang BETWEEN 1 AND 400),
    date_echeance DATE NOT NULL,
    montant_ht_centimes BIGINT NOT NULL CHECK (montant_ht_centimes > 0),
    etat TEXT NOT NULL DEFAULT 'prevue' CHECK (etat IN ('prevue', 'commandee', 'annulee')),
    commande_id UUID,
    CONSTRAINT ent_cg_contrat_echeance_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_contrat_echeance_rang_uq UNIQUE (etablissement_id, contrat_id, rang),
    CONSTRAINT ent_cg_contrat_echeance_commande_chk CHECK ((etat = 'commandee') = (commande_id IS NOT NULL)),
    CONSTRAINT ent_cg_contrat_echeance_contrat_fk FOREIGN KEY (etablissement_id, contrat_id)
        REFERENCES public.ent_cg_contrat (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_cg_contrat_echeance_date_idx ON public.ent_cg_contrat_echeance (etablissement_id, etat, date_echeance);

-- Un contrat ne se supprime jamais ; ses conditions ne changent plus une fois posées (on résilie, on en ouvre un autre).
CREATE OR REPLACE FUNCTION public.ent_trg_cg_contrat_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'contrat : jamais supprimé (résilié avec motif)';
    END IF;
    IF NEW.numero <> OLD.numero OR NEW.fournisseur_id <> OLD.fournisseur_id OR NEW.montant_echeance_ht_centimes <> OLD.montant_echeance_ht_centimes
       OR NEW.date_debut <> OLD.date_debut OR NEW.date_fin <> OLD.date_fin OR NEW.compte_id <> OLD.compte_id OR NEW.periodicite <> OLD.periodicite THEN
        RAISE EXCEPTION 'contrat : conditions figées (résilier puis ouvrir un nouveau contrat)';
    END IF;
    IF OLD.etat = 'resilie' AND NEW.etat <> 'resilie' THEN
        RAISE EXCEPTION 'contrat : résiliation définitive';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_contrat_garde ON public.ent_cg_contrat;
CREATE TRIGGER ent_cg_contrat_garde BEFORE UPDATE OR DELETE ON public.ent_cg_contrat
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_contrat_garde();

-- ───────────────────────── 2. Commandes ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_commande (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    numero TEXT NOT NULL CHECK (numero ~ '^CMD-[0-9]{4}-[0-9]{5,}$'),
    fournisseur_id UUID NOT NULL,
    objet TEXT NOT NULL CHECK (length(btrim(objet)) BETWEEN 1 AND 200),
    etat TEXT NOT NULL DEFAULT 'emise' CHECK (etat IN ('emise', 'partielle', 'recue', 'close', 'annulee')),
    -- Commande d'urgence, sans demande : le motif est obligatoire et visible du responsable.
    motif_sans_demande TEXT CHECK (motif_sans_demande IS NULL OR length(btrim(motif_sans_demande)) BETWEEN 1 AND 300),
    contrat_id UUID,
    echeance_id UUID,
    date_livraison_prevue DATE,
    lieu_livraison TEXT CHECK (lieu_livraison IS NULL OR length(btrim(lieu_livraison)) BETWEEN 1 AND 120),
    total_ht_centimes BIGINT NOT NULL CHECK (total_ht_centimes >= 0),
    total_tva_centimes BIGINT NOT NULL CHECK (total_tva_centimes >= 0),
    -- R-CG17 : un dépassement du disponible est une décision tracée, pas une interdiction.
    depassement BOOLEAN NOT NULL DEFAULT false,
    envoyee_le TIMESTAMPTZ,
    envoyee_par_user_id UUID REFERENCES public.ent_user (id),
    annulee_motif TEXT CHECK (annulee_motif IS NULL OR length(btrim(annulee_motif)) BETWEEN 1 AND 300),
    close_motif TEXT CHECK (close_motif IS NULL OR length(btrim(close_motif)) BETWEEN 1 AND 300),
    passee_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_commande_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_commande_numero_uq UNIQUE (etablissement_id, entite_id, numero),
    CONSTRAINT ent_cg_commande_annulation_chk CHECK ((etat = 'annulee') = (annulee_motif IS NOT NULL)),
    CONSTRAINT ent_cg_commande_envoi_chk CHECK ((envoyee_le IS NULL) = (envoyee_par_user_id IS NULL)),
    CONSTRAINT ent_cg_commande_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_commande_fournisseur_fk FOREIGN KEY (etablissement_id, fournisseur_id)
        REFERENCES public.ent_cg_fournisseur (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_commande_contrat_fk FOREIGN KEY (etablissement_id, contrat_id)
        REFERENCES public.ent_cg_contrat (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_commande_echeance_fk FOREIGN KEY (etablissement_id, echeance_id)
        REFERENCES public.ent_cg_contrat_echeance (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_cg_commande_etat_idx ON public.ent_cg_commande (etablissement_id, etat, cree_le);
CREATE INDEX IF NOT EXISTS ent_cg_commande_fournisseur_idx ON public.ent_cg_commande (etablissement_id, fournisseur_id);

ALTER TABLE public.ent_cg_contrat_echeance DROP CONSTRAINT IF EXISTS ent_cg_contrat_echeance_commande_fk;
ALTER TABLE public.ent_cg_contrat_echeance ADD CONSTRAINT ent_cg_contrat_echeance_commande_fk FOREIGN KEY (etablissement_id, commande_id)
    REFERENCES public.ent_cg_commande (etablissement_id, id) ON DELETE RESTRICT;

-- Une commande ne se supprime jamais (R-CG19) ; son numéro, son fournisseur et ses totaux ne changent pas ; ses états suivent le circuit.
CREATE OR REPLACE FUNCTION public.ent_trg_cg_commande_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'commande : jamais supprimée (annulée avec motif)';
    END IF;
    IF NEW.numero <> OLD.numero OR NEW.fournisseur_id <> OLD.fournisseur_id OR NEW.entite_id <> OLD.entite_id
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
DROP TRIGGER IF EXISTS ent_cg_commande_garde ON public.ent_cg_commande;
CREATE TRIGGER ent_cg_commande_garde BEFORE UPDATE OR DELETE ON public.ent_cg_commande
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_commande_garde();

-- Demandes réunies dans la commande (une commande peut regrouper plusieurs demandes d'un même fournisseur).
CREATE TABLE IF NOT EXISTS public.ent_cg_commande_demande (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    commande_id UUID NOT NULL,
    demande_id UUID NOT NULL,
    PRIMARY KEY (etablissement_id, commande_id, demande_id),
    CONSTRAINT ent_cg_commande_demande_commande_fk FOREIGN KEY (etablissement_id, commande_id)
        REFERENCES public.ent_cg_commande (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_commande_demande_demande_fk FOREIGN KEY (etablissement_id, demande_id)
        REFERENCES public.ent_cg_demande (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_cg_commande_demande_idx ON public.ent_cg_commande_demande (etablissement_id, demande_id);
DROP TRIGGER IF EXISTS ent_cg_commande_demande_ajout_seul ON public.ent_cg_commande_demande;
CREATE TRIGGER ent_cg_commande_demande_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_commande_demande
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_ajout_seul();

CREATE TABLE IF NOT EXISTS public.ent_cg_commande_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    commande_id UUID NOT NULL,
    ordre SMALLINT NOT NULL CHECK (ordre BETWEEN 1 AND 300),
    designation TEXT NOT NULL CHECK (length(btrim(designation)) BETWEEN 1 AND 200),
    quantite INTEGER NOT NULL CHECK (quantite BETWEEN 1 AND 1000000),
    unite TEXT NOT NULL DEFAULT 'u' CHECK (length(btrim(unite)) BETWEEN 1 AND 20),
    prix_unitaire_ht_centimes BIGINT NOT NULL CHECK (prix_unitaire_ht_centimes BETWEEN 0 AND 100000000000),
    tva_bp INTEGER NOT NULL CHECK (tva_bp BETWEEN 0 AND 3000),
    total_ht_centimes BIGINT NOT NULL CHECK (total_ht_centimes >= 0),
    total_tva_centimes BIGINT NOT NULL CHECK (total_tva_centimes >= 0),
    compte_id UUID NOT NULL,
    categorie_id UUID,
    demande_ligne_id UUID,
    -- Réceptions cumulées (maintenues par le service de réception, jamais saisies).
    quantite_conforme INTEGER NOT NULL DEFAULT 0 CHECK (quantite_conforme >= 0),
    quantite_ecart INTEGER NOT NULL DEFAULT 0 CHECK (quantite_ecart >= 0),
    CONSTRAINT ent_cg_commande_ligne_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_commande_ligne_ordre_uq UNIQUE (etablissement_id, commande_id, ordre),
    CONSTRAINT ent_cg_commande_ligne_total_chk CHECK (total_ht_centimes = quantite::BIGINT * prix_unitaire_ht_centimes),
    CONSTRAINT ent_cg_commande_ligne_commande_fk FOREIGN KEY (etablissement_id, commande_id)
        REFERENCES public.ent_cg_commande (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_commande_ligne_compte_fk FOREIGN KEY (etablissement_id, compte_id)
        REFERENCES public.ent_cg_compte (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_commande_ligne_categorie_fk FOREIGN KEY (etablissement_id, categorie_id)
        REFERENCES public.ent_cg_categorie_achat (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_commande_ligne_demande_ligne_fk FOREIGN KEY (etablissement_id, demande_ligne_id)
        REFERENCES public.ent_cg_demande_ligne (etablissement_id, id) ON DELETE RESTRICT
);

-- Les lignes d'une commande ne changent jamais, sauf les cumuls de réception (pour modifier, on annule et on recommande).
CREATE OR REPLACE FUNCTION public.ent_trg_cg_commande_ligne_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ligne de commande : jamais supprimée';
    END IF;
    IF NEW.commande_id <> OLD.commande_id OR NEW.ordre <> OLD.ordre OR NEW.designation <> OLD.designation OR NEW.quantite <> OLD.quantite
       OR NEW.prix_unitaire_ht_centimes <> OLD.prix_unitaire_ht_centimes OR NEW.tva_bp <> OLD.tva_bp OR NEW.compte_id <> OLD.compte_id
       OR NEW.total_ht_centimes <> OLD.total_ht_centimes OR NEW.total_tva_centimes <> OLD.total_tva_centimes THEN
        RAISE EXCEPTION 'ligne de commande : figée (annuler et recommander)';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_commande_ligne_garde ON public.ent_cg_commande_ligne;
CREATE TRIGGER ent_cg_commande_ligne_garde BEFORE UPDATE OR DELETE ON public.ent_cg_commande_ligne
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_commande_ligne_garde();

-- Une demande commandée peut redevenir commandable quand sa commande est annulée.
CREATE OR REPLACE FUNCTION public.ent_trg_cg_demande_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'demande d''achat : jamais supprimée (annulée avec motif)';
    END IF;
    IF NEW.demandeur_user_id <> OLD.demandeur_user_id OR NEW.numero <> OLD.numero OR NEW.entite_id <> OLD.entite_id THEN
        RAISE EXCEPTION 'demande d''achat : demandeur et numéro ne changent pas';
    END IF;
    IF OLD.etat IN ('refusee', 'close', 'annulee') AND NEW.etat <> OLD.etat THEN
        RAISE EXCEPTION 'demande d''achat : état % définitif', OLD.etat;
    END IF;
    IF NOT (NEW.etat = OLD.etat
         OR (OLD.etat IN ('brouillon', 'a_completer') AND NEW.etat IN ('soumise', 'annulee'))
         OR (OLD.etat = 'soumise' AND NEW.etat IN ('validee', 'refusee', 'a_completer', 'annulee'))
         OR (OLD.etat = 'validee' AND NEW.etat IN ('commandee', 'annulee'))
         OR (OLD.etat = 'commandee' AND NEW.etat IN ('close', 'validee'))) THEN
        RAISE EXCEPTION 'demande d''achat : transition % vers % refusée', OLD.etat, NEW.etat;
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

-- ───────────────────────── 3. Engagements budgétaires ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_engagement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    commande_id UUID NOT NULL,
    compte_id UUID NOT NULL,
    montant_initial_centimes BIGINT NOT NULL CHECK (montant_initial_centimes >= 0),
    montant_courant_centimes BIGINT NOT NULL CHECK (montant_courant_centimes >= 0),
    libere_le TIMESTAMPTZ,
    libere_motif TEXT CHECK (libere_motif IS NULL OR libere_motif IN ('facture', 'annulation', 'solde')),
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_engagement_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_engagement_commande_compte_uq UNIQUE (etablissement_id, commande_id, compte_id),
    CONSTRAINT ent_cg_engagement_libere_chk CHECK ((libere_le IS NULL) = (libere_motif IS NULL)),
    CONSTRAINT ent_cg_engagement_commande_fk FOREIGN KEY (etablissement_id, commande_id)
        REFERENCES public.ent_cg_commande (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_engagement_compte_fk FOREIGN KEY (etablissement_id, compte_id)
        REFERENCES public.ent_cg_compte (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_cg_engagement_actif_idx ON public.ent_cg_engagement (etablissement_id, compte_id) WHERE libere_le IS NULL;

CREATE OR REPLACE FUNCTION public.ent_trg_cg_engagement_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'engagement : jamais supprimé (libéré avec motif)';
    END IF;
    IF NEW.commande_id <> OLD.commande_id OR NEW.compte_id <> OLD.compte_id OR NEW.montant_initial_centimes <> OLD.montant_initial_centimes THEN
        RAISE EXCEPTION 'engagement : commande, compte et montant initial ne changent pas';
    END IF;
    IF OLD.libere_le IS NOT NULL AND (NEW.libere_le IS DISTINCT FROM OLD.libere_le OR NEW.montant_courant_centimes <> OLD.montant_courant_centimes) THEN
        RAISE EXCEPTION 'engagement : libération définitive';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_engagement_garde ON public.ent_cg_engagement;
CREATE TRIGGER ent_cg_engagement_garde BEFORE UPDATE OR DELETE ON public.ent_cg_engagement
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_engagement_garde();

-- Mouvements des engagements : création, ajustement (écart de prix), consommation (facture), libération. En ajout seul.
CREATE TABLE IF NOT EXISTS public.ent_cg_engagement_mouvement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    engagement_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('creation', 'ajustement', 'consommation', 'liberation')),
    delta_centimes BIGINT NOT NULL,
    motif TEXT CHECK (motif IS NULL OR length(btrim(motif)) BETWEEN 1 AND 300),
    alerte BOOLEAN NOT NULL DEFAULT false,
    par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_engagement_mouvement_engagement_fk FOREIGN KEY (etablissement_id, engagement_id)
        REFERENCES public.ent_cg_engagement (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_cg_engagement_mouvement_idx ON public.ent_cg_engagement_mouvement (etablissement_id, engagement_id, le);
DROP TRIGGER IF EXISTS ent_cg_engagement_mouvement_ajout_seul ON public.ent_cg_engagement_mouvement;
CREATE TRIGGER ent_cg_engagement_mouvement_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_engagement_mouvement
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_cg_contrat', 'ent_cg_contrat_echeance', 'ent_cg_commande', 'ent_cg_commande_demande', 'ent_cg_commande_ligne',
                           'ent_cg_engagement', 'ent_cg_engagement_mouvement']);

-- Gestes : liste fermée du journal, relue dans la contrainte courante.
DO $$
DECLARE
    v_def TEXT;
    v_actions TEXT[];
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO v_def FROM pg_constraint c
     WHERE c.conrelid = 'public.ent_cg_geste'::regclass AND c.conname = 'ent_cg_geste_action_check';
    SELECT COALESCE(array_agg(DISTINCT m[1]), ARRAY[]::TEXT[]) INTO v_actions
      FROM regexp_matches(COALESCE(v_def, ''), '([a-z][a-z0-9]*_[a-z_0-9]+)', 'g') AS m;
    v_actions := v_actions || ARRAY['commande_creee', 'commande_envoyee', 'commande_annulee', 'commande_soldee', 'engagement_ajuste',
                                    'contrat_cree', 'contrat_resilie', 'contrat_echeance_commandee', 'reception_enregistree'];
    ALTER TABLE public.ent_cg_geste DROP CONSTRAINT IF EXISTS ent_cg_geste_action_check;
    EXECUTE format('ALTER TABLE public.ent_cg_geste ADD CONSTRAINT ent_cg_geste_action_check CHECK (action = ANY (%L::text[]))',
                   (SELECT array_agg(DISTINCT a) FROM unnest(v_actions) AS a));
END
$$;
