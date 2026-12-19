-- 2968 — Socle 48 (comptabilité), lot CG3 : demandes d'achat (`48_COMPTABILITE.md` §11.1, R-CG16, R-CG17, R-CG19, R-CG23). Catalogue
-- d'articles, demande (états datés, jamais supprimée), lignes (HT, taux de TVA, compte d'imputation), devis joints, validations en ajout
-- seul. Le circuit est : demandeur → responsable (`achats.valider`) → direction (`budget.voter`) au-delà du seuil ou en cas de
-- dépassement du disponible. Personne ne valide sa propre demande ; la direction n'est pas le responsable. Montants en centimes, aucune
-- colonne JSON ni tableau (D-036). Additive et rejouable.

-- ───────────────────────── 1. Catalogue ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_catalogue_article (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    code TEXT NOT NULL CHECK (code ~ '^[A-Z0-9_-]{2,30}$'),
    designation TEXT NOT NULL CHECK (length(btrim(designation)) BETWEEN 1 AND 200),
    unite TEXT NOT NULL DEFAULT 'u' CHECK (length(btrim(unite)) BETWEEN 1 AND 20),
    prix_unitaire_ht_centimes BIGINT NOT NULL CHECK (prix_unitaire_ht_centimes BETWEEN 0 AND 100000000000),
    tva_bp INTEGER NOT NULL DEFAULT 2000 CHECK (tva_bp BETWEEN 0 AND 3000),
    categorie_id UUID,
    fournisseur_id UUID,
    actif BOOLEAN NOT NULL DEFAULT true,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_catalogue_article_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_catalogue_article_code_uq UNIQUE (etablissement_id, entite_id, code),
    CONSTRAINT ent_cg_catalogue_article_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_catalogue_article_categorie_fk FOREIGN KEY (etablissement_id, categorie_id)
        REFERENCES public.ent_cg_categorie_achat (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_catalogue_article_fournisseur_fk FOREIGN KEY (etablissement_id, fournisseur_id)
        REFERENCES public.ent_cg_fournisseur (etablissement_id, id) ON DELETE RESTRICT
);

-- ───────────────────────── 2. Demandes ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_demande (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    numero TEXT NOT NULL CHECK (numero ~ '^DA-[0-9]{4}-[0-9]{5,}$'),
    objet TEXT NOT NULL CHECK (length(btrim(objet)) BETWEEN 1 AND 200),
    -- Forme canonique de l'objet (doublon probable : même objet, même montant, 30 jours).
    objet_normalise TEXT NOT NULL CHECK (length(objet_normalise) BETWEEN 1 AND 200),
    demandeur_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    etat TEXT NOT NULL DEFAULT 'brouillon'
        CHECK (etat IN ('brouillon', 'soumise', 'a_completer', 'validee', 'refusee', 'commandee', 'close', 'annulee')),
    fournisseur_id UUID,
    fournisseur_suggere TEXT CHECK (fournisseur_suggere IS NULL OR length(btrim(fournisseur_suggere)) BETWEEN 1 AND 160),
    date_souhaitee DATE,
    lieu_livraison TEXT CHECK (lieu_livraison IS NULL OR length(btrim(lieu_livraison)) BETWEEN 1 AND 120),
    justification TEXT CHECK (justification IS NULL OR length(btrim(justification)) BETWEEN 1 AND 500),
    total_ht_centimes BIGINT NOT NULL DEFAULT 0 CHECK (total_ht_centimes >= 0),
    total_tva_centimes BIGINT NOT NULL DEFAULT 0 CHECK (total_tva_centimes >= 0),
    -- Fixés à la soumission : qui doit encore valider, dépassement du disponible, dérogation à la règle des deux devis.
    niveau_requis TEXT CHECK (niveau_requis IS NULL OR niveau_requis IN ('responsable', 'direction')),
    etape_attendue TEXT CHECK (etape_attendue IS NULL OR etape_attendue IN ('responsable', 'direction')),
    depassement BOOLEAN NOT NULL DEFAULT false,
    derogation_devis_motif TEXT CHECK (derogation_devis_motif IS NULL OR length(btrim(derogation_devis_motif)) BETWEEN 1 AND 300),
    soumise_le TIMESTAMPTZ,
    valide_1_par_user_id UUID REFERENCES public.ent_user (id),
    valide_1_le TIMESTAMPTZ,
    valide_2_par_user_id UUID REFERENCES public.ent_user (id),
    valide_2_le TIMESTAMPTZ,
    motif_decision TEXT CHECK (motif_decision IS NULL OR length(btrim(motif_decision)) BETWEEN 1 AND 300),
    annulee_motif TEXT CHECK (annulee_motif IS NULL OR length(btrim(annulee_motif)) BETWEEN 1 AND 300),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_demande_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_demande_numero_uq UNIQUE (etablissement_id, entite_id, numero),
    CONSTRAINT ent_cg_demande_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_demande_fournisseur_fk FOREIGN KEY (etablissement_id, fournisseur_id)
        REFERENCES public.ent_cg_fournisseur (etablissement_id, id) ON DELETE RESTRICT,
    -- R-CG23 : personne ne valide sa propre demande ; les deux validations sont de deux personnes différentes.
    CONSTRAINT ent_cg_demande_valide_1_chk CHECK (valide_1_par_user_id IS NULL OR valide_1_par_user_id <> demandeur_user_id),
    CONSTRAINT ent_cg_demande_valide_2_chk CHECK (valide_2_par_user_id IS NULL
        OR (valide_2_par_user_id <> demandeur_user_id AND valide_2_par_user_id IS DISTINCT FROM valide_1_par_user_id)),
    CONSTRAINT ent_cg_demande_valide_ordre_chk CHECK (valide_2_par_user_id IS NULL OR valide_1_par_user_id IS NOT NULL),
    CONSTRAINT ent_cg_demande_refus_chk CHECK (etat <> 'refusee' OR motif_decision IS NOT NULL),
    CONSTRAINT ent_cg_demande_annulation_chk CHECK ((etat = 'annulee') = (annulee_motif IS NOT NULL)),
    CONSTRAINT ent_cg_demande_soumission_chk CHECK (etat IN ('brouillon', 'a_completer', 'annulee') OR soumise_le IS NOT NULL)
);
CREATE INDEX IF NOT EXISTS ent_cg_demande_demandeur_idx ON public.ent_cg_demande (etablissement_id, demandeur_user_id, etat);
CREATE INDEX IF NOT EXISTS ent_cg_demande_etat_idx ON public.ent_cg_demande (etablissement_id, etat, soumise_le);

-- Une demande ne se supprime jamais (R-CG19) ; son demandeur et son numéro ne changent pas ; les états suivent le circuit.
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
         OR (OLD.etat = 'commandee' AND NEW.etat = 'close')) THEN
        RAISE EXCEPTION 'demande d''achat : transition % vers % refusée', OLD.etat, NEW.etat;
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_demande_garde ON public.ent_cg_demande;
CREATE TRIGGER ent_cg_demande_garde BEFORE UPDATE OR DELETE ON public.ent_cg_demande
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_demande_garde();

-- ───────────────────────── 3. Lignes ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_demande_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    demande_id UUID NOT NULL,
    ordre SMALLINT NOT NULL CHECK (ordre BETWEEN 1 AND 100),
    designation TEXT NOT NULL CHECK (length(btrim(designation)) BETWEEN 1 AND 200),
    quantite INTEGER NOT NULL CHECK (quantite BETWEEN 1 AND 1000000),
    unite TEXT NOT NULL DEFAULT 'u' CHECK (length(btrim(unite)) BETWEEN 1 AND 20),
    prix_unitaire_ht_centimes BIGINT NOT NULL CHECK (prix_unitaire_ht_centimes BETWEEN 0 AND 100000000000),
    tva_bp INTEGER NOT NULL CHECK (tva_bp BETWEEN 0 AND 3000),
    total_ht_centimes BIGINT NOT NULL CHECK (total_ht_centimes >= 0),
    total_tva_centimes BIGINT NOT NULL CHECK (total_tva_centimes >= 0),
    compte_id UUID NOT NULL,
    categorie_id UUID,
    article_id UUID,
    CONSTRAINT ent_cg_demande_ligne_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_demande_ligne_ordre_uq UNIQUE (etablissement_id, demande_id, ordre),
    CONSTRAINT ent_cg_demande_ligne_demande_fk FOREIGN KEY (etablissement_id, demande_id)
        REFERENCES public.ent_cg_demande (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_demande_ligne_compte_fk FOREIGN KEY (etablissement_id, compte_id)
        REFERENCES public.ent_cg_compte (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_demande_ligne_categorie_fk FOREIGN KEY (etablissement_id, categorie_id)
        REFERENCES public.ent_cg_categorie_achat (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_demande_ligne_article_fk FOREIGN KEY (etablissement_id, article_id)
        REFERENCES public.ent_cg_catalogue_article (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_demande_ligne_total_chk CHECK (total_ht_centimes = quantite::BIGINT * prix_unitaire_ht_centimes)
);

-- Les lignes (et les devis) ne bougent que tant que la demande est un brouillon ou à compléter.
CREATE OR REPLACE FUNCTION public.ent_trg_cg_demande_ligne_garde() RETURNS trigger AS $$
DECLARE
    v_ref RECORD;
    v_etat TEXT;
BEGIN
    v_ref := CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END;
    SELECT d.etat INTO v_etat FROM public.ent_cg_demande d WHERE d.etablissement_id = v_ref.etablissement_id AND d.id = v_ref.demande_id;
    IF v_etat IS DISTINCT FROM 'brouillon' AND v_etat IS DISTINCT FROM 'a_completer' THEN
        RAISE EXCEPTION 'demande d''achat : lignes et devis figés hors brouillon et « à compléter »';
    END IF;
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_demande_ligne_garde ON public.ent_cg_demande_ligne;
CREATE TRIGGER ent_cg_demande_ligne_garde BEFORE INSERT OR UPDATE OR DELETE ON public.ent_cg_demande_ligne
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_demande_ligne_garde();

-- ───────────────────────── 4. Devis joints ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_demande_devis (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    demande_id UUID NOT NULL,
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 160),
    montant_ttc_centimes BIGINT NOT NULL CHECK (montant_ttc_centimes > 0 AND montant_ttc_centimes <= 100000000000),
    piece_reference TEXT CHECK (piece_reference IS NULL OR length(btrim(piece_reference)) BETWEEN 1 AND 160),
    retenu BOOLEAN NOT NULL DEFAULT false,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_demande_devis_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_demande_devis_demande_fk FOREIGN KEY (etablissement_id, demande_id)
        REFERENCES public.ent_cg_demande (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_cg_demande_devis_idx ON public.ent_cg_demande_devis (etablissement_id, demande_id);
DROP TRIGGER IF EXISTS ent_cg_demande_devis_garde ON public.ent_cg_demande_devis;
CREATE TRIGGER ent_cg_demande_devis_garde BEFORE INSERT OR UPDATE OR DELETE ON public.ent_cg_demande_devis
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_demande_ligne_garde();

-- ───────────────────────── 5. Validations (ajout seul) ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_demande_validation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    demande_id UUID NOT NULL,
    etape TEXT NOT NULL CHECK (etape IN ('soumission', 'responsable', 'direction', 'annulation', 'commande')),
    decision TEXT NOT NULL CHECK (decision IN ('soumise', 'valide', 'refuse', 'a_completer', 'annulee', 'commandee')),
    par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    motif TEXT CHECK (motif IS NULL OR length(btrim(motif)) BETWEEN 1 AND 300),
    CONSTRAINT ent_cg_demande_validation_demande_fk FOREIGN KEY (etablissement_id, demande_id)
        REFERENCES public.ent_cg_demande (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_cg_demande_validation_idx ON public.ent_cg_demande_validation (etablissement_id, demande_id, le);
DROP TRIGGER IF EXISTS ent_cg_demande_validation_ajout_seul ON public.ent_cg_demande_validation;
CREATE TRIGGER ent_cg_demande_validation_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_demande_validation
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_cg_catalogue_article', 'ent_cg_demande', 'ent_cg_demande_ligne', 'ent_cg_demande_devis', 'ent_cg_demande_validation']);

DO $$
DECLARE
    v_def TEXT;
    v_actions TEXT[];
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO v_def FROM pg_constraint c
     WHERE c.conrelid = 'public.ent_cg_geste'::regclass AND c.conname = 'ent_cg_geste_action_check';
    SELECT COALESCE(array_agg(DISTINCT m[1]), ARRAY[]::TEXT[]) INTO v_actions
      FROM regexp_matches(COALESCE(v_def, ''), '([a-z][a-z0-9]*_[a-z_0-9]+)', 'g') AS m;
    v_actions := v_actions || ARRAY['article_catalogue_cree', 'article_catalogue_modifie', 'demande_creee', 'demande_modifiee',
                                    'demande_soumise', 'demande_validee', 'demande_refusee', 'demande_a_completer', 'demande_annulee',
                                    'demande_commandee'];
    ALTER TABLE public.ent_cg_geste DROP CONSTRAINT IF EXISTS ent_cg_geste_action_check;
    EXECUTE format('ALTER TABLE public.ent_cg_geste ADD CONSTRAINT ent_cg_geste_action_check CHECK (action = ANY (%L::text[]))',
                   (SELECT array_agg(DISTINCT a) FROM unnest(v_actions) AS a));
END
$$;
