-- 3102 — Socle 48 (comptabilité), lot CG3b : demandes d'achat récurrentes (« lait le lundi »), relances du valideur, réglages d'achats
-- (`48_COMPTABILITE.md` §11.1, R-CG19, R-CG23). Le regroupement de demandes en commande réutilise `ent_cg_commande_demande` (CG4a) :
-- aucune table nouvelle pour lui. Une récurrence ne soumet jamais : elle prépare un **brouillon** par échéance, son propriétaire
-- le relit, l'ajuste et le soumet (les contrôles d'enveloppe, de devis et de doublon s'appliquent alors comme pour toute demande).
-- Idempotence : une échéance = au plus une occurrence (clé primaire). Aucune colonne JSON ni BYTEA (D-036). Additive et rejouable.

-- ───────────────────────── 1. Réglages d'achats ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_achat_relance_parametre (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    -- Une demande soumise sans décision depuis ce nombre de jours déclenche une première relance aux valideurs.
    relance_apres_jours INTEGER NOT NULL DEFAULT 3 CHECK (relance_apres_jours BETWEEN 1 AND 60),
    relance_intervalle_jours INTEGER NOT NULL DEFAULT 2 CHECK (relance_intervalle_jours BETWEEN 1 AND 60),
    relance_max INTEGER NOT NULL DEFAULT 4 CHECK (relance_max BETWEEN 1 AND 20),
    -- Une échéance de récurrence plus ancienne que ce délai n'est pas rattrapée (on ne prépare pas des brouillons périmés).
    rattrapage_max_jours INTEGER NOT NULL DEFAULT 7 CHECK (rattrapage_max_jours BETWEEN 0 AND 60),
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, entite_id),
    CONSTRAINT ent_cg_achat_relance_parametre_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT
);

-- ───────────────────────── 2. Demandes récurrentes ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_demande_recurrente (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    objet TEXT NOT NULL CHECK (length(btrim(objet)) BETWEEN 1 AND 200),
    demandeur_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    fournisseur_id UUID,
    fournisseur_suggere TEXT CHECK (fournisseur_suggere IS NULL OR length(btrim(fournisseur_suggere)) BETWEEN 1 AND 160),
    lieu_livraison TEXT CHECK (lieu_livraison IS NULL OR length(btrim(lieu_livraison)) BETWEEN 1 AND 120),
    justification TEXT CHECK (justification IS NULL OR length(btrim(justification)) BETWEEN 1 AND 500),
    periodicite TEXT NOT NULL CHECK (periodicite IN ('hebdomadaire', 'mensuelle')),
    -- ISO : 1 = lundi … 7 = dimanche ; mensuelle : jour 1 à 28 (jamais de fin de mois ambiguë).
    jour_semaine SMALLINT CHECK (jour_semaine IS NULL OR jour_semaine BETWEEN 1 AND 7),
    jour_du_mois SMALLINT CHECK (jour_du_mois IS NULL OR jour_du_mois BETWEEN 1 AND 28),
    date_debut DATE NOT NULL,
    date_fin DATE,
    prochaine_echeance DATE,
    etat TEXT NOT NULL DEFAULT 'active' CHECK (etat IN ('active', 'suspendue', 'terminee')),
    motif_etat TEXT CHECK (motif_etat IS NULL OR length(btrim(motif_etat)) BETWEEN 1 AND 300),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_demande_recurrente_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_demande_recurrente_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_demande_recurrente_fournisseur_fk FOREIGN KEY (etablissement_id, fournisseur_id)
        REFERENCES public.ent_cg_fournisseur (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_demande_recurrente_jour_chk CHECK (
        (periodicite = 'hebdomadaire' AND jour_semaine IS NOT NULL AND jour_du_mois IS NULL)
        OR (periodicite = 'mensuelle' AND jour_du_mois IS NOT NULL AND jour_semaine IS NULL)),
    CONSTRAINT ent_cg_demande_recurrente_dates_chk CHECK (date_fin IS NULL OR date_fin >= date_debut),
    CONSTRAINT ent_cg_demande_recurrente_prochaine_chk CHECK (
        (etat = 'terminee' AND prochaine_echeance IS NULL) OR (etat <> 'terminee' AND prochaine_echeance IS NOT NULL)),
    CONSTRAINT ent_cg_demande_recurrente_motif_chk CHECK (etat = 'active' OR motif_etat IS NOT NULL)
);
CREATE INDEX IF NOT EXISTS ent_cg_demande_recurrente_echeance_idx
    ON public.ent_cg_demande_recurrente (etablissement_id, entite_id, prochaine_echeance) WHERE etat = 'active';
CREATE INDEX IF NOT EXISTS ent_cg_demande_recurrente_demandeur_idx
    ON public.ent_cg_demande_recurrente (etablissement_id, demandeur_user_id);

-- Lignes du modèle : on garde la saisie (code d'article, prix éventuel…), pas le résultat. À chaque échéance les lignes sont
-- résolues de nouveau : le prix du catalogue du jour s'applique, un article désactivé fait échouer l'échéance (tracée, notifiée).
CREATE TABLE IF NOT EXISTS public.ent_cg_demande_recurrente_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    recurrente_id UUID NOT NULL,
    ordre SMALLINT NOT NULL CHECK (ordre BETWEEN 1 AND 100),
    designation TEXT CHECK (designation IS NULL OR length(btrim(designation)) BETWEEN 1 AND 200),
    quantite INTEGER NOT NULL CHECK (quantite BETWEEN 1 AND 1000000),
    unite TEXT CHECK (unite IS NULL OR length(btrim(unite)) BETWEEN 1 AND 20),
    pu_ht_centimes BIGINT CHECK (pu_ht_centimes IS NULL OR pu_ht_centimes BETWEEN 0 AND 100000000000),
    tva_bp INTEGER CHECK (tva_bp IS NULL OR tva_bp BETWEEN 0 AND 3000),
    compte_numero TEXT CHECK (compte_numero IS NULL OR length(btrim(compte_numero)) BETWEEN 1 AND 20),
    categorie_code TEXT CHECK (categorie_code IS NULL OR length(btrim(categorie_code)) BETWEEN 1 AND 40),
    article_code TEXT CHECK (article_code IS NULL OR length(btrim(article_code)) BETWEEN 1 AND 40),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_demande_recurrente_ligne_ordre_uq UNIQUE (etablissement_id, recurrente_id, ordre),
    CONSTRAINT ent_cg_demande_recurrente_ligne_fk FOREIGN KEY (etablissement_id, recurrente_id)
        REFERENCES public.ent_cg_demande_recurrente (etablissement_id, id) ON DELETE CASCADE
);

-- Une échéance, une issue : le brouillon préparé, l'échéance ignorée (trop ancienne) ou l'échec (cause lisible). Ajout seul.
CREATE TABLE IF NOT EXISTS public.ent_cg_demande_occurrence (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    recurrente_id UUID NOT NULL,
    echeance DATE NOT NULL,
    issue TEXT NOT NULL CHECK (issue IN ('generee', 'ignoree', 'echec')),
    demande_id UUID,
    detail TEXT CHECK (detail IS NULL OR length(btrim(detail)) BETWEEN 1 AND 300),
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, recurrente_id, echeance),
    CONSTRAINT ent_cg_demande_occurrence_rec_fk FOREIGN KEY (etablissement_id, recurrente_id)
        REFERENCES public.ent_cg_demande_recurrente (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_demande_occurrence_demande_fk FOREIGN KEY (etablissement_id, demande_id)
        REFERENCES public.ent_cg_demande (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_demande_occurrence_issue_chk CHECK ((issue = 'generee') = (demande_id IS NOT NULL)),
    CONSTRAINT ent_cg_demande_occurrence_detail_chk CHECK (issue = 'generee' OR detail IS NOT NULL)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_cg_demande_occurrence_demande_uq
    ON public.ent_cg_demande_occurrence (etablissement_id, demande_id) WHERE demande_id IS NOT NULL;
DROP TRIGGER IF EXISTS ent_cg_demande_occurrence_ajout_seul ON public.ent_cg_demande_occurrence;
CREATE TRIGGER ent_cg_demande_occurrence_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_demande_occurrence
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_ajout_seul();

-- ───────────────────────── 3. Relances du valideur ─────────────────────────
-- Chaque relance d'une demande soumise est consignée (qui, quand, auto ou manuelle, combien de valideurs prévenus). Ajout seul.
CREATE TABLE IF NOT EXISTS public.ent_cg_demande_relance (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    demande_id UUID NOT NULL,
    mode TEXT NOT NULL CHECK (mode IN ('auto', 'manuelle')),
    etape TEXT NOT NULL CHECK (etape IN ('responsable', 'direction')),
    par_user_id UUID REFERENCES public.ent_user (id),
    nb_destinataires INTEGER NOT NULL CHECK (nb_destinataires >= 0),
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_demande_relance_demande_fk FOREIGN KEY (etablissement_id, demande_id)
        REFERENCES public.ent_cg_demande (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_demande_relance_auteur_chk CHECK ((mode = 'manuelle') = (par_user_id IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS ent_cg_demande_relance_idx ON public.ent_cg_demande_relance (etablissement_id, demande_id, le DESC);
DROP TRIGGER IF EXISTS ent_cg_demande_relance_ajout_seul ON public.ent_cg_demande_relance;
CREATE TRIGGER ent_cg_demande_relance_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_demande_relance
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_cg_achat_relance_parametre', 'ent_cg_demande_recurrente', 'ent_cg_demande_recurrente_ligne',
                           'ent_cg_demande_occurrence', 'ent_cg_demande_relance']);

-- Gestes du journal (liste fermée) : on relit la contrainte courante et on y ajoute ceux de CG3b.
DO $$
DECLARE
    v_def TEXT;
    v_actions TEXT ARRAY;
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO v_def FROM pg_constraint c
     WHERE c.conrelid = 'public.ent_cg_geste'::regclass AND c.conname = 'ent_cg_geste_action_check';
    SELECT COALESCE(array_agg(DISTINCT m[1]), '{}'::TEXT ARRAY) INTO v_actions
      FROM regexp_matches(COALESCE(v_def, ''), '([a-z][a-z0-9]*_[a-z_0-9]+)', 'g') AS m;
    v_actions := v_actions || ARRAY['demande_recurrente_creee', 'demande_recurrente_modifiee', 'demande_recurrente_suspendue',
                                    'demande_recurrente_reprise', 'demande_recurrente_terminee', 'demande_recurrente_generee',
                                    'demande_relancee', 'achats_parametre_modifie'];
    ALTER TABLE public.ent_cg_geste DROP CONSTRAINT IF EXISTS ent_cg_geste_action_check;
    EXECUTE format('ALTER TABLE public.ent_cg_geste ADD CONSTRAINT ent_cg_geste_action_check CHECK (action = ANY (%L::text ARRAY))',
                   (SELECT array_agg(DISTINCT a) FROM unnest(v_actions) AS a));
END
$$;
