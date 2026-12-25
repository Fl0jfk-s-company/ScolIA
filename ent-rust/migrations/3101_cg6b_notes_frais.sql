-- 3101 — Socle 48 (comptabilité), lot CG6b : notes de frais (`48_COMPTABILITE.md` §11.4, CCG-31, R-CG22, R-CG23, R-CG46, R-CG54).
-- Un agent avance de l'argent de sa poche : note (brouillon → soumise → validée → comptabilisée → payée) avec des lignes de dépense
-- (justificatif = objet du socle 7) ou de frais kilométriques (barème paramétré, cumul annuel par agent). Hors paie (R-CG22) : le tiers
-- est un tiers « personnel » (collectif 421000), jamais une prime déguisée (49). Personne ne valide sa propre note (R-CG23). Les notes ne
-- sont visibles que de leur agent, du valideur et du comptable (R-CG54) ; la direction ne voit que des totaux par personne.
-- Le règlement a sa propre table (`ent_cg_note_frais_reglement`) : `ent_cg_paiement` (2972) reste réservée aux lots fournisseurs.
-- Montants en centimes, aucune colonne JSON ni BYTEA (D-036). Additive et rejouable.

-- ───────────────────────── 1. Réglages et barème kilométrique ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_note_frais_parametre (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    -- Au-delà, la direction (`budget.voter`) valide en plus du responsable.
    plafond_note_centimes BIGINT NOT NULL DEFAULT 50000 CHECK (plafond_note_centimes BETWEEN 0 AND 100000000000),
    -- Une ligne au-dessus de ce montant exige un motif de dérogation à la soumission.
    plafond_ligne_centimes BIGINT NOT NULL DEFAULT 30000 CHECK (plafond_ligne_centimes BETWEEN 0 AND 100000000000),
    -- Ancienneté maximale d'une dépense à la soumission (jours).
    anciennete_max_jours INTEGER NOT NULL DEFAULT 365 CHECK (anciennete_max_jours BETWEEN 1 AND 3650),
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, entite_id),
    CONSTRAINT ent_cg_note_frais_parametre_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT
);

-- Barème kilométrique d'une année : indemnité = d × a (jusqu'à d1), d × b + c (jusqu'à d2), d × e (au-delà). Les coefficients sont
-- en millièmes d'euro par kilomètre, le forfait c en centimes. Valeurs livrées = barème fiscal des véhicules, À CONFIRMER chaque année
-- par l'expert-comptable [NV] : elles se corrigent ligne par ligne (`comptabilite.parametrer`).
CREATE TABLE IF NOT EXISTS public.ent_cg_note_frais_bareme (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    annee INTEGER NOT NULL CHECK (annee BETWEEN 2000 AND 2100),
    vehicule TEXT NOT NULL DEFAULT 'auto' CHECK (vehicule IN ('auto')),
    cv_min SMALLINT NOT NULL CHECK (cv_min BETWEEN 1 AND 50),
    cv_max SMALLINT NOT NULL CHECK (cv_max BETWEEN 1 AND 50),
    d1_max_km INTEGER NOT NULL DEFAULT 5000 CHECK (d1_max_km > 0),
    d2_max_km INTEGER NOT NULL DEFAULT 20000 CHECK (d2_max_km > 0),
    tranche1_milli INTEGER NOT NULL CHECK (tranche1_milli BETWEEN 1 AND 5000),
    tranche2_milli INTEGER NOT NULL CHECK (tranche2_milli BETWEEN 1 AND 5000),
    tranche2_forfait_centimes BIGINT NOT NULL CHECK (tranche2_forfait_centimes BETWEEN 0 AND 10000000),
    tranche3_milli INTEGER NOT NULL CHECK (tranche3_milli BETWEEN 1 AND 5000),
    a_confirmer BOOLEAN NOT NULL DEFAULT true,
    maj_par_user_id UUID REFERENCES public.ent_user (id),
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_note_frais_bareme_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_note_frais_bareme_cv_uq UNIQUE (etablissement_id, entite_id, annee, vehicule, cv_min),
    CONSTRAINT ent_cg_note_frais_bareme_cv_chk CHECK (cv_min <= cv_max),
    CONSTRAINT ent_cg_note_frais_bareme_d_chk CHECK (d1_max_km < d2_max_km),
    CONSTRAINT ent_cg_note_frais_bareme_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT
);

-- ───────────────────────── 2. Tiers « personnel » d'un agent ─────────────────────────
-- Un agent a au plus un tiers « personnel » par entité (numéro lisible `S000012`, jamais de nom, R-CG21).
CREATE TABLE IF NOT EXISTS public.ent_cg_agent_tiers (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    agent_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    tiers_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, entite_id, agent_user_id),
    CONSTRAINT ent_cg_agent_tiers_tiers_uq UNIQUE (etablissement_id, tiers_id),
    CONSTRAINT ent_cg_agent_tiers_tiers_fk FOREIGN KEY (etablissement_id, tiers_id)
        REFERENCES public.ent_cg_tiers (etablissement_id, id) ON DELETE RESTRICT
);

-- ───────────────────────── 3. Notes de frais ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_note_frais (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    numero TEXT NOT NULL CHECK (numero ~ '^NF-[0-9]{4}-[0-9]{5,}$'),
    agent_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    objet TEXT NOT NULL CHECK (length(btrim(objet)) BETWEEN 1 AND 200),
    etat TEXT NOT NULL DEFAULT 'brouillon'
        CHECK (etat IN ('brouillon', 'soumise', 'a_completer', 'validee', 'refusee', 'comptabilisee', 'payee', 'annulee')),
    total_ht_centimes BIGINT NOT NULL DEFAULT 0 CHECK (total_ht_centimes >= 0),
    total_tva_centimes BIGINT NOT NULL DEFAULT 0 CHECK (total_tva_centimes >= 0),
    total_ttc_centimes BIGINT NOT NULL DEFAULT 0 CHECK (total_ttc_centimes >= 0),
    nb_lignes INTEGER NOT NULL DEFAULT 0 CHECK (nb_lignes BETWEEN 0 AND 100),
    -- Fixés à la soumission : qui doit valider (la note d'un détenteur de `budget.voter` se valide par la direction, R-CG46).
    niveau_requis TEXT CHECK (niveau_requis IS NULL OR niveau_requis IN ('responsable', 'direction')),
    etape_attendue TEXT CHECK (etape_attendue IS NULL OR etape_attendue IN ('responsable', 'direction')),
    derogation_plafond_motif TEXT CHECK (derogation_plafond_motif IS NULL OR length(btrim(derogation_plafond_motif)) BETWEEN 1 AND 300),
    soumise_le TIMESTAMPTZ,
    valide_1_par_user_id UUID REFERENCES public.ent_user (id),
    valide_1_le TIMESTAMPTZ,
    valide_2_par_user_id UUID REFERENCES public.ent_user (id),
    valide_2_le TIMESTAMPTZ,
    motif_decision TEXT CHECK (motif_decision IS NULL OR length(btrim(motif_decision)) BETWEEN 1 AND 300),
    annulee_motif TEXT CHECK (annulee_motif IS NULL OR length(btrim(annulee_motif)) BETWEEN 1 AND 300),
    tiers_id UUID,
    ecriture_id UUID,
    comptabilisee_par_user_id UUID REFERENCES public.ent_user (id),
    comptabilisee_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_note_frais_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_note_frais_numero_uq UNIQUE (etablissement_id, entite_id, numero),
    CONSTRAINT ent_cg_note_frais_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_note_frais_tiers_fk FOREIGN KEY (etablissement_id, tiers_id)
        REFERENCES public.ent_cg_tiers (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_note_frais_ecriture_fk FOREIGN KEY (etablissement_id, ecriture_id)
        REFERENCES public.ent_cg_ecriture (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_note_frais_total_chk CHECK (total_ttc_centimes = total_ht_centimes + total_tva_centimes),
    -- R-CG23 : l'agent ne valide jamais sa propre note ; la direction est une autre personne que le responsable.
    CONSTRAINT ent_cg_note_frais_valide_1_chk CHECK (valide_1_par_user_id IS NULL OR valide_1_par_user_id <> agent_user_id),
    CONSTRAINT ent_cg_note_frais_valide_2_chk CHECK (valide_2_par_user_id IS NULL
        OR (valide_2_par_user_id <> agent_user_id AND valide_2_par_user_id IS DISTINCT FROM valide_1_par_user_id)),
    CONSTRAINT ent_cg_note_frais_compta_agent_chk CHECK (comptabilisee_par_user_id IS NULL OR comptabilisee_par_user_id <> agent_user_id),
    CONSTRAINT ent_cg_note_frais_valide_etat_chk CHECK (etat NOT IN ('validee', 'comptabilisee', 'payee') OR (valide_1_par_user_id IS NOT NULL AND nb_lignes > 0)),
    CONSTRAINT ent_cg_note_frais_compta_chk CHECK (etat NOT IN ('comptabilisee', 'payee') OR (ecriture_id IS NOT NULL AND tiers_id IS NOT NULL)),
    CONSTRAINT ent_cg_note_frais_annulee_chk CHECK ((etat = 'annulee') = (annulee_motif IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS ent_cg_note_frais_agent_idx ON public.ent_cg_note_frais (etablissement_id, agent_user_id, cree_le);
CREATE INDEX IF NOT EXISTS ent_cg_note_frais_etat_idx ON public.ent_cg_note_frais (etablissement_id, etat);

-- Une note ne se supprime jamais (R-CG19) ; son agent, son numéro et son entité ne changent pas ; ses états suivent le circuit ; une
-- fois validée, ses montants sont figés.
CREATE OR REPLACE FUNCTION public.ent_trg_cg_note_frais_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'note de frais : jamais supprimée (annulée avec motif)';
    END IF;
    IF NEW.numero <> OLD.numero OR NEW.agent_user_id <> OLD.agent_user_id OR NEW.entite_id <> OLD.entite_id THEN
        RAISE EXCEPTION 'note de frais : numéro, agent et entité ne changent pas';
    END IF;
    IF OLD.etat IN ('refusee', 'payee', 'annulee') AND NEW.etat <> OLD.etat THEN
        RAISE EXCEPTION 'note de frais : état % définitif', OLD.etat;
    END IF;
    IF NOT (NEW.etat = OLD.etat
         OR (OLD.etat = 'brouillon' AND NEW.etat IN ('soumise', 'annulee'))
         OR (OLD.etat = 'a_completer' AND NEW.etat IN ('soumise', 'annulee'))
         OR (OLD.etat = 'soumise' AND NEW.etat IN ('validee', 'refusee', 'a_completer', 'annulee'))
         OR (OLD.etat = 'validee' AND NEW.etat IN ('comptabilisee', 'annulee'))
         OR (OLD.etat = 'comptabilisee' AND NEW.etat = 'payee')) THEN
        RAISE EXCEPTION 'note de frais : transition % vers % refusée', OLD.etat, NEW.etat;
    END IF;
    IF OLD.etat IN ('validee', 'comptabilisee', 'payee')
       AND (NEW.total_ht_centimes <> OLD.total_ht_centimes OR NEW.total_tva_centimes <> OLD.total_tva_centimes
            OR NEW.total_ttc_centimes <> OLD.total_ttc_centimes OR NEW.nb_lignes <> OLD.nb_lignes
            OR NEW.valide_1_par_user_id IS DISTINCT FROM OLD.valide_1_par_user_id) THEN
        RAISE EXCEPTION 'note de frais : montants et validation figés après validation';
    END IF;
    IF OLD.etat IN ('comptabilisee', 'payee')
       AND (NEW.ecriture_id IS DISTINCT FROM OLD.ecriture_id OR NEW.tiers_id IS DISTINCT FROM OLD.tiers_id) THEN
        RAISE EXCEPTION 'note de frais : écriture et tiers figés';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_note_frais_garde ON public.ent_cg_note_frais;
CREATE TRIGGER ent_cg_note_frais_garde BEFORE UPDATE OR DELETE ON public.ent_cg_note_frais
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_note_frais_garde();

-- ───────────────────────── 4. Lignes ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_note_frais_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    note_id UUID NOT NULL,
    ordre SMALLINT NOT NULL CHECK (ordre BETWEEN 1 AND 100),
    date_depense DATE NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('repas', 'transport', 'hebergement', 'peage_parking', 'fournitures', 'autre', 'kilometrique')),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 200),
    montant_ht_centimes BIGINT NOT NULL CHECK (montant_ht_centimes >= 0),
    tva_bp INTEGER NOT NULL DEFAULT 0 CHECK (tva_bp BETWEEN 0 AND 3000),
    montant_tva_centimes BIGINT NOT NULL CHECK (montant_tva_centimes >= 0),
    montant_ttc_centimes BIGINT NOT NULL CHECK (montant_ttc_centimes > 0 AND montant_ttc_centimes = montant_ht_centimes + montant_tva_centimes),
    compte_id UUID NOT NULL,
    -- Frais kilométriques : trajet, distance, puissance fiscale, année du barème et cumul de l'agent avant cette ligne.
    trajet TEXT CHECK (trajet IS NULL OR length(btrim(trajet)) BETWEEN 1 AND 200),
    distance_km INTEGER CHECK (distance_km IS NULL OR distance_km BETWEEN 1 AND 5000),
    cv_fiscaux SMALLINT CHECK (cv_fiscaux IS NULL OR cv_fiscaux BETWEEN 1 AND 50),
    bareme_id UUID,
    cumul_avant_km INTEGER CHECK (cumul_avant_km IS NULL OR cumul_avant_km >= 0),
    justificatif_objet_id UUID,
    CONSTRAINT ent_cg_note_frais_ligne_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_note_frais_ligne_ordre_uq UNIQUE (etablissement_id, note_id, ordre),
    CONSTRAINT ent_cg_note_frais_ligne_note_fk FOREIGN KEY (etablissement_id, note_id)
        REFERENCES public.ent_cg_note_frais (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_note_frais_ligne_compte_fk FOREIGN KEY (etablissement_id, compte_id)
        REFERENCES public.ent_cg_compte (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_note_frais_ligne_bareme_fk FOREIGN KEY (etablissement_id, bareme_id)
        REFERENCES public.ent_cg_note_frais_bareme (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_note_frais_ligne_objet_fk FOREIGN KEY (etablissement_id, justificatif_objet_id)
        REFERENCES public.ent_objet (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_note_frais_ligne_km_chk CHECK (
        (nature = 'kilometrique') = (distance_km IS NOT NULL AND cv_fiscaux IS NOT NULL AND bareme_id IS NOT NULL AND trajet IS NOT NULL AND cumul_avant_km IS NOT NULL)),
    -- Une indemnité kilométrique n'a pas de TVA.
    CONSTRAINT ent_cg_note_frais_ligne_km_tva_chk CHECK (nature <> 'kilometrique' OR (tva_bp = 0 AND montant_tva_centimes = 0))
);
CREATE INDEX IF NOT EXISTS ent_cg_note_frais_ligne_objet_idx ON public.ent_cg_note_frais_ligne (etablissement_id, justificatif_objet_id)
    WHERE justificatif_objet_id IS NOT NULL;

-- Les lignes ne changent que tant que la note est en brouillon ou « à compléter » (le service remplace les lignes en bloc).
CREATE OR REPLACE FUNCTION public.ent_trg_cg_note_frais_ligne_garde() RETURNS trigger AS $$
DECLARE
    v_etat TEXT;
    v_note UUID;
    v_etab UUID;
BEGIN
    v_note := CASE WHEN TG_OP = 'INSERT' THEN NEW.note_id ELSE OLD.note_id END;
    v_etab := CASE WHEN TG_OP = 'INSERT' THEN NEW.etablissement_id ELSE OLD.etablissement_id END;
    SELECT etat INTO v_etat FROM public.ent_cg_note_frais WHERE etablissement_id = v_etab AND id = v_note;
    IF v_etat IS NULL OR v_etat NOT IN ('brouillon', 'a_completer') THEN
        RAISE EXCEPTION 'note de frais : les lignes ne changent plus (note %)', COALESCE(v_etat, 'introuvable');
    END IF;
    RETURN CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_note_frais_ligne_garde ON public.ent_cg_note_frais_ligne;
CREATE TRIGGER ent_cg_note_frais_ligne_garde BEFORE INSERT OR UPDATE OR DELETE ON public.ent_cg_note_frais_ligne
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_note_frais_ligne_garde();

-- ───────────────────────── 5. Décisions et règlement (ajout seul) ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_note_frais_decision (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    note_id UUID NOT NULL,
    etape TEXT NOT NULL CHECK (etape IN ('soumission', 'responsable', 'direction', 'comptabilisation', 'reglement', 'annulation')),
    decision TEXT NOT NULL CHECK (decision IN ('soumise', 'valide', 'refuse', 'a_completer', 'comptabilisee', 'reglee', 'annulee')),
    par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    le TIMESTAMPTZ NOT NULL,
    motif TEXT CHECK (motif IS NULL OR length(btrim(motif)) BETWEEN 1 AND 300),
    CONSTRAINT ent_cg_note_frais_decision_note_fk FOREIGN KEY (etablissement_id, note_id)
        REFERENCES public.ent_cg_note_frais (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_cg_note_frais_decision_idx ON public.ent_cg_note_frais_decision (etablissement_id, note_id, le);
DROP TRIGGER IF EXISTS ent_cg_note_frais_decision_ajout_seul ON public.ent_cg_note_frais_decision;
CREATE TRIGGER ent_cg_note_frais_decision_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_note_frais_decision
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_ajout_seul();

-- Règlement : un seul par note, créé avec son écriture de banque ; jamais modifié.
CREATE TABLE IF NOT EXISTS public.ent_cg_note_frais_reglement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    note_id UUID NOT NULL,
    moyen TEXT NOT NULL CHECK (moyen IN ('virement', 'cheque')),
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0),
    date_reglement DATE NOT NULL,
    reference TEXT CHECK (reference IS NULL OR length(btrim(reference)) BETWEEN 1 AND 80),
    ecriture_id UUID NOT NULL,
    regle_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    regle_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_cg_note_frais_reglement_note_uq UNIQUE (etablissement_id, note_id),
    CONSTRAINT ent_cg_note_frais_reglement_note_fk FOREIGN KEY (etablissement_id, note_id)
        REFERENCES public.ent_cg_note_frais (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_note_frais_reglement_ecriture_fk FOREIGN KEY (etablissement_id, ecriture_id)
        REFERENCES public.ent_cg_ecriture (etablissement_id, id) ON DELETE RESTRICT
);
DROP TRIGGER IF EXISTS ent_cg_note_frais_reglement_ajout_seul ON public.ent_cg_note_frais_reglement;
CREATE TRIGGER ent_cg_note_frais_reglement_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_note_frais_reglement
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_cg_note_frais_parametre', 'ent_cg_note_frais_bareme', 'ent_cg_agent_tiers', 'ent_cg_note_frais',
                           'ent_cg_note_frais_ligne', 'ent_cg_note_frais_decision', 'ent_cg_note_frais_reglement']);

-- Gestes du journal (liste fermée) : on relit la contrainte courante et on y ajoute les gestes des notes de frais.
DO $$
DECLARE
    v_def TEXT;
    v_actions TEXT ARRAY;
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO v_def FROM pg_constraint c
     WHERE c.conrelid = 'public.ent_cg_geste'::regclass AND c.conname = 'ent_cg_geste_action_check';
    SELECT COALESCE(array_agg(DISTINCT m[1]), '{}'::TEXT ARRAY) INTO v_actions
      FROM regexp_matches(COALESCE(v_def, ''), '([a-z][a-z0-9]*_[a-z_0-9]+)', 'g') AS m;
    v_actions := v_actions || ARRAY['note_frais_creee', 'note_frais_modifiee', 'note_frais_soumise', 'note_frais_validee',
                                    'note_frais_refusee', 'note_frais_a_completer', 'note_frais_annulee', 'note_frais_comptabilisee',
                                    'note_frais_reglee', 'note_frais_consultee', 'note_frais_bareme_modifie', 'note_frais_parametre_modifie'];
    ALTER TABLE public.ent_cg_geste DROP CONSTRAINT IF EXISTS ent_cg_geste_action_check;
    EXECUTE format('ALTER TABLE public.ent_cg_geste ADD CONSTRAINT ent_cg_geste_action_check CHECK (action = ANY (%L::text ARRAY))',
                   (SELECT array_agg(DISTINCT a) FROM unnest(v_actions) AS a));
END
$$;
