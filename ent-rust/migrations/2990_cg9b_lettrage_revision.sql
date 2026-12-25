-- 2990 — Socle 48 (comptabilité), lot CG9b : lettrage, rapprochement avec la balance du cabinet, dossier de révision (`48_COMPTABILITE.md`).
-- Le lettrage lui-même reste porté par les lignes d'écriture (`lettrage_code`, `lettre_le` : seul changement admis sur une écriture
-- validée, migration 2964). Cette migration ajoute ce qui le rend traçable : le LOT de lettrage (code unique par entité, mode, auteur,
-- délettrage motivé) et les lignes qu'il a réunies (ajout seul, conservées après délettrage). Elle ajoute aussi l'import de la balance
-- du cabinet (immuable, avec justification des écarts) et le statut de revue de chaque compte (préparé par l'un, revu par un autre).
-- Aucune colonne JSON ni tableau ; montants en centimes ; aucune donnée nominative. Additive et rejouable.

-- ───────────────────────── 1. Lots de lettrage ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_lettrage (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    compte_id UUID NOT NULL,
    tiers_id UUID,
    code TEXT NOT NULL CHECK (code ~ '^[A-Z]{1,12}$'),
    mode TEXT NOT NULL CHECK (mode IN ('manuel', 'automatique')),
    regle TEXT CHECK (regle IS NULL OR regle IN ('piece', 'montant')),
    nb_lignes INTEGER NOT NULL CHECK (nb_lignes >= 2),
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0),
    lettre_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    lettre_le TIMESTAMPTZ NOT NULL,
    delettre_par_user_id UUID REFERENCES public.ent_user (id),
    delettre_le TIMESTAMPTZ,
    delettre_motif TEXT CHECK (delettre_motif IS NULL OR length(btrim(delettre_motif)) BETWEEN 3 AND 300),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_lettrage_etab_id_uq UNIQUE (etablissement_id, id),
    -- Un code ne sert qu'une fois dans l'entité, même après délettrage : la trace n'est jamais ambiguë.
    CONSTRAINT ent_cg_lettrage_code_uq UNIQUE (etablissement_id, entite_id, code),
    CONSTRAINT ent_cg_lettrage_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_lettrage_compte_fk FOREIGN KEY (etablissement_id, compte_id)
        REFERENCES public.ent_cg_compte (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_lettrage_tiers_fk FOREIGN KEY (etablissement_id, tiers_id)
        REFERENCES public.ent_cg_tiers (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_lettrage_delettre_chk CHECK (
        (delettre_le IS NULL) = (delettre_par_user_id IS NULL) AND (delettre_le IS NULL) = (delettre_motif IS NULL))
);
CREATE INDEX IF NOT EXISTS ent_cg_lettrage_compte_idx ON public.ent_cg_lettrage (etablissement_id, compte_id, tiers_id);

CREATE TABLE IF NOT EXISTS public.ent_cg_lettrage_ligne (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lettrage_id UUID NOT NULL,
    ligne_id UUID NOT NULL,
    PRIMARY KEY (etablissement_id, lettrage_id, ligne_id),
    CONSTRAINT ent_cg_lettrage_ligne_lettrage_fk FOREIGN KEY (etablissement_id, lettrage_id)
        REFERENCES public.ent_cg_lettrage (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_lettrage_ligne_ligne_fk FOREIGN KEY (etablissement_id, ligne_id)
        REFERENCES public.ent_cg_ecriture_ligne (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_cg_lettrage_ligne_ligne_idx ON public.ent_cg_lettrage_ligne (etablissement_id, ligne_id);

-- Garde du lot : jamais supprimé ; seul le délettrage (une fois) le modifie.
CREATE OR REPLACE FUNCTION public.ent_trg_cg_lettrage_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'lettrage : aucune suppression (délettrer)';
    END IF;
    IF OLD.delettre_le IS NOT NULL THEN
        RAISE EXCEPTION 'lettrage : déjà délettré, trace immuable';
    END IF;
    IF NEW.delettre_le IS NULL OR NEW.id <> OLD.id OR NEW.etablissement_id <> OLD.etablissement_id OR NEW.entite_id <> OLD.entite_id
       OR NEW.compte_id <> OLD.compte_id OR NEW.tiers_id IS DISTINCT FROM OLD.tiers_id OR NEW.code <> OLD.code OR NEW.mode <> OLD.mode
       OR NEW.regle IS DISTINCT FROM OLD.regle OR NEW.nb_lignes <> OLD.nb_lignes OR NEW.montant_centimes <> OLD.montant_centimes
       OR NEW.lettre_par_user_id <> OLD.lettre_par_user_id OR NEW.lettre_le <> OLD.lettre_le THEN
        RAISE EXCEPTION 'lettrage : seul le délettrage motivé modifie un lot';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_lettrage_garde ON public.ent_cg_lettrage;
CREATE TRIGGER ent_cg_lettrage_garde BEFORE UPDATE OR DELETE ON public.ent_cg_lettrage
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_lettrage_garde();

-- Lignes d'un lot : ajout seul.
CREATE OR REPLACE FUNCTION public.ent_trg_cg_lettrage_ligne_ajout_seul() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'lettrage : lignes du lot en ajout seul';
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_lettrage_ligne_ajout_seul ON public.ent_cg_lettrage_ligne;
CREATE TRIGGER ent_cg_lettrage_ligne_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_lettrage_ligne
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_lettrage_ligne_ajout_seul();

-- Un lettrage ne porte que des lignes d'écritures validées, du même compte et du même tiers, et dont le total débit égale le total
-- crédit (contrôlé à la fin de la transaction par le serveur ; la base refuse déjà une ligne étrangère au lot).
CREATE OR REPLACE FUNCTION public.ent_trg_cg_lettrage_ligne_insert() RETURNS trigger AS $$
DECLARE
    v_lot RECORD;
    v_ligne RECORD;
BEGIN
    SELECT compte_id, tiers_id INTO v_lot FROM public.ent_cg_lettrage WHERE etablissement_id = NEW.etablissement_id AND id = NEW.lettrage_id;
    SELECT l.compte_id, l.tiers_id, e.etat INTO v_ligne
      FROM public.ent_cg_ecriture_ligne l
      JOIN public.ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id
     WHERE l.etablissement_id = NEW.etablissement_id AND l.id = NEW.ligne_id;
    IF v_ligne.etat IS DISTINCT FROM 'validee' THEN
        RAISE EXCEPTION 'lettrage : écriture non validée';
    END IF;
    IF v_ligne.compte_id <> v_lot.compte_id OR v_ligne.tiers_id IS DISTINCT FROM v_lot.tiers_id THEN
        RAISE EXCEPTION 'lettrage : ligne d''un autre compte ou d''un autre tiers';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_lettrage_ligne_insert ON public.ent_cg_lettrage_ligne;
CREATE TRIGGER ent_cg_lettrage_ligne_insert BEFORE INSERT ON public.ent_cg_lettrage_ligne
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_lettrage_ligne_insert();

-- ───────────────────────── 2. Balance du cabinet ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_balance_cabinet (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    exercice_id UUID NOT NULL,
    date_balance DATE NOT NULL,
    source TEXT NOT NULL CHECK (length(btrim(source)) BETWEEN 1 AND 120),
    empreinte TEXT NOT NULL CHECK (empreinte ~ '^[0-9a-f]{64}$'),
    nb_comptes INTEGER NOT NULL CHECK (nb_comptes >= 1),
    importee_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    importee_le TIMESTAMPTZ NOT NULL,
    annulee_par_user_id UUID REFERENCES public.ent_user (id),
    annulee_le TIMESTAMPTZ,
    annulee_motif TEXT CHECK (annulee_motif IS NULL OR length(btrim(annulee_motif)) BETWEEN 3 AND 300),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_balance_cabinet_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_balance_cabinet_exercice_fk FOREIGN KEY (etablissement_id, exercice_id)
        REFERENCES public.ent_cg_exercice (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_balance_cabinet_annulee_chk CHECK (
        (annulee_le IS NULL) = (annulee_par_user_id IS NULL) AND (annulee_le IS NULL) = (annulee_motif IS NULL))
);
-- Le même fichier ne s'importe pas deux fois pour la même date tant que la première n'est pas annulée.
CREATE UNIQUE INDEX IF NOT EXISTS ent_cg_balance_cabinet_vivante_uq
    ON public.ent_cg_balance_cabinet (etablissement_id, exercice_id, date_balance, empreinte) WHERE annulee_le IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_cg_balance_cabinet_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    balance_id UUID NOT NULL,
    compte_numero TEXT NOT NULL CHECK (compte_numero ~ '^[1-9][0-9]{1,9}$'),
    libelle TEXT CHECK (libelle IS NULL OR length(btrim(libelle)) BETWEEN 1 AND 160),
    debit_centimes BIGINT NOT NULL DEFAULT 0 CHECK (debit_centimes >= 0),
    credit_centimes BIGINT NOT NULL DEFAULT 0 CHECK (credit_centimes >= 0),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_balance_cabinet_ligne_compte_uq UNIQUE (etablissement_id, balance_id, compte_numero),
    CONSTRAINT ent_cg_balance_cabinet_ligne_balance_fk FOREIGN KEY (etablissement_id, balance_id)
        REFERENCES public.ent_cg_balance_cabinet (etablissement_id, id) ON DELETE RESTRICT
);

-- Balance importée : immuable ; seule l'annulation motivée (une fois) change l'en-tête, les lignes importées sont immuables, les justifications se remplacent.
CREATE OR REPLACE FUNCTION public.ent_trg_cg_balance_cabinet_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'balance du cabinet : aucune suppression (annuler)';
    END IF;
    IF OLD.annulee_le IS NOT NULL THEN
        RAISE EXCEPTION 'balance du cabinet : annulée, trace immuable';
    END IF;
    IF NEW.annulee_le IS NULL OR NEW.id <> OLD.id OR NEW.etablissement_id <> OLD.etablissement_id OR NEW.entite_id <> OLD.entite_id
       OR NEW.exercice_id <> OLD.exercice_id OR NEW.date_balance <> OLD.date_balance OR NEW.source <> OLD.source
       OR NEW.empreinte <> OLD.empreinte OR NEW.nb_comptes <> OLD.nb_comptes OR NEW.importee_le <> OLD.importee_le
       OR NEW.importee_par_user_id <> OLD.importee_par_user_id THEN
        RAISE EXCEPTION 'balance du cabinet : seule l''annulation motivée modifie l''import';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_balance_cabinet_garde ON public.ent_cg_balance_cabinet;
CREATE TRIGGER ent_cg_balance_cabinet_garde BEFORE UPDATE OR DELETE ON public.ent_cg_balance_cabinet
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_balance_cabinet_garde();

CREATE OR REPLACE FUNCTION public.ent_trg_cg_balance_cabinet_ligne_garde() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'balance du cabinet : lignes importées immuables (annuler l''import)';
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_balance_cabinet_ligne_garde ON public.ent_cg_balance_cabinet_ligne;
CREATE TRIGGER ent_cg_balance_cabinet_ligne_garde BEFORE UPDATE OR DELETE ON public.ent_cg_balance_cabinet_ligne
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_balance_cabinet_ligne_garde();

-- Justification d'un écart, compte par compte (y compris un compte absent du fichier du cabinet) : le texte se remplace, l'auteur et
-- la date suivent ; le compte et la balance ne changent pas.
CREATE TABLE IF NOT EXISTS public.ent_cg_balance_cabinet_justification (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    balance_id UUID NOT NULL,
    compte_numero TEXT NOT NULL CHECK (compte_numero ~ '^[1-9][0-9]{1,9}$'),
    texte TEXT NOT NULL CHECK (length(btrim(texte)) BETWEEN 3 AND 500),
    par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    le TIMESTAMPTZ NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_balance_cabinet_justif_uq UNIQUE (etablissement_id, balance_id, compte_numero),
    CONSTRAINT ent_cg_balance_cabinet_justif_balance_fk FOREIGN KEY (etablissement_id, balance_id)
        REFERENCES public.ent_cg_balance_cabinet (etablissement_id, id) ON DELETE RESTRICT
);
CREATE OR REPLACE FUNCTION public.ent_trg_cg_balance_cabinet_justif_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'balance du cabinet : aucune suppression de justification';
    END IF;
    IF NEW.id <> OLD.id OR NEW.etablissement_id <> OLD.etablissement_id OR NEW.balance_id <> OLD.balance_id
       OR NEW.compte_numero <> OLD.compte_numero THEN
        RAISE EXCEPTION 'balance du cabinet : seul le texte d''une justification se remplace';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_balance_cabinet_justif_garde ON public.ent_cg_balance_cabinet_justification;
CREATE TRIGGER ent_cg_balance_cabinet_justif_garde BEFORE UPDATE OR DELETE ON public.ent_cg_balance_cabinet_justification
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_balance_cabinet_justif_garde();

-- ───────────────────────── 3. Dossier de révision ─────────────────────────
-- Un compte d'un exercice : à revoir → préparé (par une personne) → revu (par une AUTRE personne, R-CG23).
CREATE TABLE IF NOT EXISTS public.ent_cg_revision_compte (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    exercice_id UUID NOT NULL,
    compte_id UUID NOT NULL,
    statut TEXT NOT NULL DEFAULT 'a_revoir' CHECK (statut IN ('a_revoir', 'prepare', 'revu')),
    commentaire TEXT CHECK (commentaire IS NULL OR length(btrim(commentaire)) BETWEEN 1 AND 500),
    prepare_par_user_id UUID REFERENCES public.ent_user (id),
    prepare_le TIMESTAMPTZ,
    revu_par_user_id UUID REFERENCES public.ent_user (id),
    revu_le TIMESTAMPTZ,
    solde_au_visa_centimes BIGINT,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_revision_compte_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_revision_compte_uq UNIQUE (etablissement_id, exercice_id, compte_id),
    CONSTRAINT ent_cg_revision_compte_exercice_fk FOREIGN KEY (etablissement_id, exercice_id)
        REFERENCES public.ent_cg_exercice (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_revision_compte_compte_fk FOREIGN KEY (etablissement_id, compte_id)
        REFERENCES public.ent_cg_compte (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_revision_compte_etat_chk CHECK (
        (statut = 'a_revoir') = (prepare_le IS NULL)
        AND (prepare_le IS NULL) = (prepare_par_user_id IS NULL)
        AND (statut = 'revu') = (revu_le IS NOT NULL AND revu_par_user_id IS NOT NULL)
        AND (statut = 'a_revoir' OR solde_au_visa_centimes IS NOT NULL)),
    CONSTRAINT ent_cg_revision_compte_autre_chk CHECK (revu_par_user_id IS NULL OR revu_par_user_id <> prepare_par_user_id)
);

-- Visas remplacés : quand le solde d'un compte revu change, il se prépare de nouveau ; l'ancien visa est gardé ici.
CREATE TABLE IF NOT EXISTS public.ent_cg_revision_visa (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    revision_id UUID NOT NULL,
    prepare_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    prepare_le TIMESTAMPTZ NOT NULL,
    revu_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    revu_le TIMESTAMPTZ NOT NULL,
    solde_au_visa_centimes BIGINT NOT NULL,
    commentaire TEXT,
    remplace_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_revision_visa_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_revision_visa_compte_fk FOREIGN KEY (etablissement_id, revision_id)
        REFERENCES public.ent_cg_revision_compte (etablissement_id, id) ON DELETE RESTRICT
);
CREATE OR REPLACE FUNCTION public.ent_trg_cg_revision_visa_ajout_seul() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'révision : historique des visas en ajout seul';
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_revision_visa_ajout_seul ON public.ent_cg_revision_visa;
CREATE TRIGGER ent_cg_revision_visa_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_revision_visa
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_revision_visa_ajout_seul();

CREATE OR REPLACE FUNCTION public.ent_trg_cg_revision_compte_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'révision : aucune suppression';
    END IF;
    IF OLD.statut = 'revu' THEN
        -- Seule sortie d'un visa : une nouvelle préparation sur un solde différent ; le visa remplacé est conservé.
        IF NEW.statut <> 'prepare' OR NEW.solde_au_visa_centimes IS NOT DISTINCT FROM OLD.solde_au_visa_centimes THEN
            RAISE EXCEPTION 'révision : compte revu, visa immuable';
        END IF;
        INSERT INTO public.ent_cg_revision_visa (etablissement_id, revision_id, prepare_par_user_id, prepare_le, revu_par_user_id, revu_le,
                                                 solde_au_visa_centimes, commentaire)
        VALUES (OLD.etablissement_id, OLD.id, OLD.prepare_par_user_id, OLD.prepare_le, OLD.revu_par_user_id, OLD.revu_le,
                OLD.solde_au_visa_centimes, OLD.commentaire);
    END IF;
    IF NEW.exercice_id <> OLD.exercice_id OR NEW.compte_id <> OLD.compte_id OR NEW.entite_id <> OLD.entite_id THEN
        RAISE EXCEPTION 'révision : exercice et compte ne changent pas';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_revision_compte_garde ON public.ent_cg_revision_compte;
CREATE TRIGGER ent_cg_revision_compte_garde BEFORE UPDATE OR DELETE ON public.ent_cg_revision_compte
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_revision_compte_garde();

SELECT ent_rls_poser(ARRAY['ent_cg_lettrage', 'ent_cg_lettrage_ligne', 'ent_cg_balance_cabinet', 'ent_cg_balance_cabinet_ligne', 'ent_cg_balance_cabinet_justification',
                           'ent_cg_revision_compte', 'ent_cg_revision_visa']);
