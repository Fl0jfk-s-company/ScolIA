-- 2973 — Socle 48 (comptabilité), lot CG7b : trésorerie (`48_COMPTABILITE.md` §11, `LOTS_COMPTA_FICHES_CODE.md` CG7b).
-- Comptes bancaires (IBAN jamais en clair : forme masquée + empreinte), relevés importés par FICHIER (aucun identifiant bancaire d'utilisateur,
-- R-CG30) et mouvements idempotents par empreinte, rapprochement bancaire (un mouvement, une ou plusieurs lignes d'écriture du compte 512),
-- état de rapprochement mensuel signé (pièce de clôture, préparateur ≠ signataire, R-CG23), caisse (opérations, comptages contrôlés) et
-- prévisions manuelles de trésorerie. Aucune colonne JSON, tableau ni BYTEA ; montants en centimes ; états datés plutôt que DELETE.
-- Additive et rejouable.

-- ───────────────────────── Comptes bancaires ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_compte_bancaire (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 80),
    compte_id UUID NOT NULL,
    iban_masque TEXT NOT NULL CHECK (length(iban_masque) BETWEEN 8 AND 40),
    iban_empreinte TEXT NOT NULL CHECK (iban_empreinte ~ '^[0-9a-f]{64}$'),
    bic TEXT CHECK (bic IS NULL OR bic ~ '^[A-Z0-9]{8}([A-Z0-9]{3})?$'),
    -- Point de départ du rapprochement : solde de la banque au début de ce jour (identique à celui de la comptabilité).
    date_depart DATE NOT NULL,
    solde_depart_centimes BIGINT NOT NULL CHECK (solde_depart_centimes BETWEEN -1000000000000 AND 1000000000000),
    actif BOOLEAN NOT NULL DEFAULT true,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_compte_bancaire_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_compte_bancaire_compte_uq UNIQUE (etablissement_id, compte_id),
    CONSTRAINT ent_cg_compte_bancaire_iban_uq UNIQUE (etablissement_id, iban_empreinte),
    CONSTRAINT ent_cg_compte_bancaire_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_compte_bancaire_compte_fk FOREIGN KEY (etablissement_id, compte_id)
        REFERENCES public.ent_cg_compte (etablissement_id, id) ON DELETE RESTRICT
);

-- Le compte comptable est un compte « banque » (512…) de la même entité ; le point de départ et le compte ne changent plus dès qu'un
-- relevé existe.
CREATE OR REPLACE FUNCTION public.ent_trg_cg_compte_bancaire_garde() RETURNS trigger AS $$
DECLARE
    v_c RECORD;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'compte bancaire : se désactive, ne se supprime pas';
    END IF;
    SELECT c.numero, c.entite_id, c.actif INTO v_c FROM public.ent_cg_compte c
     WHERE c.etablissement_id = NEW.etablissement_id AND c.id = NEW.compte_id;
    IF v_c.numero IS NULL OR v_c.numero NOT LIKE '512%' OR v_c.entite_id <> NEW.entite_id THEN
        RAISE EXCEPTION 'compte bancaire : un compte 512 de la même entité est requis';
    END IF;
    IF TG_OP = 'INSERT' THEN
        IF NOT v_c.actif THEN
            RAISE EXCEPTION 'compte bancaire : compte comptable inactif';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.compte_id <> OLD.compte_id OR NEW.iban_empreinte <> OLD.iban_empreinte OR NEW.entite_id <> OLD.entite_id
       OR ((NEW.date_depart <> OLD.date_depart OR NEW.solde_depart_centimes <> OLD.solde_depart_centimes)
           AND EXISTS (SELECT 1 FROM public.ent_cg_releve r
                        WHERE r.etablissement_id = OLD.etablissement_id AND r.compte_bancaire_id = OLD.id)) THEN
        RAISE EXCEPTION 'compte bancaire : compte, IBAN et point de départ figés dès le premier relevé';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

-- ───────────────────────── Relevés et mouvements ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_releve (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    compte_bancaire_id UUID NOT NULL,
    format TEXT NOT NULL CHECK (format IN ('camt053', 'ofx', 'csv')),
    date_debut DATE NOT NULL,
    date_fin DATE NOT NULL,
    solde_initial_centimes BIGINT NOT NULL CHECK (solde_initial_centimes BETWEEN -1000000000000 AND 1000000000000),
    solde_final_centimes BIGINT NOT NULL CHECK (solde_final_centimes BETWEEN -1000000000000 AND 1000000000000),
    nb_mouvements INTEGER NOT NULL CHECK (nb_mouvements BETWEEN 0 AND 20000),
    nb_avant_depart INTEGER NOT NULL DEFAULT 0 CHECK (nb_avant_depart >= 0),
    empreinte_fichier TEXT NOT NULL CHECK (empreinte_fichier ~ '^[0-9a-f]{64}$'),
    importe_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    importe_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_releve_etab_id_uq UNIQUE (etablissement_id, id),
    -- Même fichier importé deux fois : idempotent (R-CG30).
    CONSTRAINT ent_cg_releve_fichier_uq UNIQUE (etablissement_id, compte_bancaire_id, empreinte_fichier),
    CONSTRAINT ent_cg_releve_dates_chk CHECK (date_debut <= date_fin),
    CONSTRAINT ent_cg_releve_compte_fk FOREIGN KEY (etablissement_id, compte_bancaire_id)
        REFERENCES public.ent_cg_compte_bancaire (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_cg_mouvement_bancaire (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    compte_bancaire_id UUID NOT NULL,
    releve_id UUID NOT NULL,
    date_operation DATE NOT NULL,
    date_valeur DATE,
    -- Positif : crédit du compte bancaire (encaissement) ; négatif : débit (décaissement).
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes <> 0 AND montant_centimes BETWEEN -1000000000000 AND 1000000000000),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 200),
    reference TEXT CHECK (reference IS NULL OR length(btrim(reference)) BETWEEN 1 AND 100),
    contrepartie TEXT CHECK (contrepartie IS NULL OR length(btrim(contrepartie)) BETWEEN 1 AND 120),
    contrepartie_iban_empreinte TEXT CHECK (contrepartie_iban_empreinte IS NULL OR contrepartie_iban_empreinte ~ '^[0-9a-f]{64}$'),
    empreinte TEXT NOT NULL CHECK (empreinte ~ '^[0-9a-f]{64}$'),
    etat TEXT NOT NULL DEFAULT 'a_rapprocher' CHECK (etat IN ('a_rapprocher', 'rapproche', 'ignore')),
    motif_ignore TEXT CHECK (motif_ignore IS NULL OR length(btrim(motif_ignore)) BETWEEN 1 AND 200),
    traite_par_user_id UUID REFERENCES public.ent_user (id),
    traite_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_mouvement_etab_id_uq UNIQUE (etablissement_id, id),
    -- Relevés qui se recouvrent : le même mouvement n'entre qu'une fois.
    CONSTRAINT ent_cg_mouvement_empreinte_uq UNIQUE (etablissement_id, compte_bancaire_id, empreinte),
    CONSTRAINT ent_cg_mouvement_releve_fk FOREIGN KEY (etablissement_id, releve_id)
        REFERENCES public.ent_cg_releve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_mouvement_compte_fk FOREIGN KEY (etablissement_id, compte_bancaire_id)
        REFERENCES public.ent_cg_compte_bancaire (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_mouvement_ignore_chk CHECK ((etat = 'ignore') = (motif_ignore IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS ent_cg_mouvement_date_idx ON public.ent_cg_mouvement_bancaire (etablissement_id, compte_bancaire_id, date_operation);
CREATE INDEX IF NOT EXISTS ent_cg_mouvement_etat_idx ON public.ent_cg_mouvement_bancaire (etablissement_id, compte_bancaire_id, etat);

-- Ajout seul (relevés, journal de caisse…).
CREATE OR REPLACE FUNCTION public.ent_trg_cg_tresorerie_ajout_seul() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION '% : en ajout seul', TG_TABLE_NAME;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_releve_ajout_seul ON public.ent_cg_releve;
CREATE TRIGGER ent_cg_releve_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_releve
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_tresorerie_ajout_seul();

-- ───────────────────────── Rapprochement ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_rapprochement_bancaire (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    compte_bancaire_id UUID NOT NULL,
    mouvement_id UUID NOT NULL,
    ligne_id UUID NOT NULL REFERENCES public.ent_cg_ecriture_ligne (id) ON DELETE RESTRICT,
    mode TEXT NOT NULL CHECK (mode IN ('auto', 'manuel')),
    score SMALLINT NOT NULL CHECK (score BETWEEN 0 AND 100),
    rapproche_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    rapproche_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    defait_le TIMESTAMPTZ,
    defait_par_user_id UUID REFERENCES public.ent_user (id),
    motif_defait TEXT CHECK (motif_defait IS NULL OR length(btrim(motif_defait)) BETWEEN 1 AND 200),
    CONSTRAINT ent_cg_rapprochement_bancaire_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_rapprochement_bancaire_mouvement_fk FOREIGN KEY (etablissement_id, mouvement_id)
        REFERENCES public.ent_cg_mouvement_bancaire (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_rapprochement_bancaire_compte_fk FOREIGN KEY (etablissement_id, compte_bancaire_id)
        REFERENCES public.ent_cg_compte_bancaire (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_rapprochement_bancaire_defait_chk CHECK (
        (defait_le IS NULL) = (defait_par_user_id IS NULL) AND (defait_le IS NULL) = (motif_defait IS NULL))
);
-- Une ligne d'écriture n'est rapprochée qu'une fois à la fois (mouvement rapproché deux fois refusé).
CREATE UNIQUE INDEX IF NOT EXISTS ent_cg_rapprochement_bancaire_ligne_actif_uq ON public.ent_cg_rapprochement_bancaire (etablissement_id, ligne_id)
    WHERE defait_le IS NULL;
CREATE INDEX IF NOT EXISTS ent_cg_rapprochement_bancaire_mouvement_idx ON public.ent_cg_rapprochement_bancaire (etablissement_id, mouvement_id);

CREATE TABLE IF NOT EXISTS public.ent_cg_etat_rapprochement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    compte_bancaire_id UUID NOT NULL,
    mois DATE NOT NULL CHECK (mois = date_trunc('month', mois)::date),
    solde_releve_centimes BIGINT NOT NULL,
    solde_comptable_centimes BIGINT NOT NULL,
    mouvements_en_attente_centimes BIGINT NOT NULL,
    nb_mouvements_en_attente INTEGER NOT NULL CHECK (nb_mouvements_en_attente >= 0),
    ecritures_en_attente_centimes BIGINT NOT NULL,
    nb_ecritures_en_attente INTEGER NOT NULL CHECK (nb_ecritures_en_attente >= 0),
    ecart_inexplique_centimes BIGINT NOT NULL,
    etat TEXT NOT NULL DEFAULT 'prepare' CHECK (etat IN ('prepare', 'signe')),
    prepare_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    prepare_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    signe_par_user_id UUID REFERENCES public.ent_user (id),
    signe_le TIMESTAMPTZ,
    empreinte TEXT NOT NULL CHECK (empreinte ~ '^[0-9a-f]{64}$'),
    CONSTRAINT ent_cg_etat_rapprochement_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_etat_rapprochement_mois_uq UNIQUE (etablissement_id, compte_bancaire_id, mois),
    CONSTRAINT ent_cg_etat_rapprochement_compte_fk FOREIGN KEY (etablissement_id, compte_bancaire_id)
        REFERENCES public.ent_cg_compte_bancaire (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_etat_rapprochement_signe_chk CHECK ((etat = 'signe') = (signe_le IS NOT NULL AND signe_par_user_id IS NOT NULL)),
    -- R-CG23 : qui prépare ne signe pas ; on ne signe qu'un état dont l'écart est entièrement expliqué.
    CONSTRAINT ent_cg_etat_rapprochement_separation_chk CHECK (signe_par_user_id IS NULL OR signe_par_user_id <> prepare_par_user_id),
    CONSTRAINT ent_cg_etat_rapprochement_ecart_chk CHECK (etat <> 'signe' OR ecart_inexplique_centimes = 0)
);

-- Garde du rapprochement : à l'insertion, mouvement à rapprocher, ligne d'une écriture validée du compte de la banque ; une défaite
-- n'a lieu que dans un mois dont l'état n'est pas signé ; rien d'autre ne change.
CREATE OR REPLACE FUNCTION public.ent_trg_cg_rapprochement_garde() RETURNS trigger AS $$
DECLARE
    v_m RECORD;
    v_b RECORD;
    v_l RECORD;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'rapprochement : se défait, ne se supprime pas';
    END IF;
    SELECT m.etat, m.date_operation, m.compte_bancaire_id INTO v_m FROM public.ent_cg_mouvement_bancaire m
     WHERE m.etablissement_id = NEW.etablissement_id AND m.id = NEW.mouvement_id;
    SELECT b.compte_id, b.date_depart INTO v_b FROM public.ent_cg_compte_bancaire b
     WHERE b.etablissement_id = NEW.etablissement_id AND b.id = NEW.compte_bancaire_id;
    SELECT e.etat, e.date_ecriture, l.compte_id, l.etablissement_id INTO v_l
      FROM public.ent_cg_ecriture_ligne l
      JOIN public.ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id
     WHERE l.id = NEW.ligne_id;
    IF TG_OP = 'INSERT' THEN
        IF v_m.compte_bancaire_id IS DISTINCT FROM NEW.compte_bancaire_id THEN
            RAISE EXCEPTION 'rapprochement : mouvement d''un autre compte bancaire';
        END IF;
        IF v_m.etat <> 'a_rapprocher' THEN
            RAISE EXCEPTION 'rapprochement : mouvement déjà traité';
        END IF;
        IF v_l.etablissement_id IS DISTINCT FROM NEW.etablissement_id OR v_l.etat IS DISTINCT FROM 'validee'
           OR v_l.compte_id IS DISTINCT FROM v_b.compte_id THEN
            RAISE EXCEPTION 'rapprochement : ligne d''une écriture validée du compte de cette banque requise';
        END IF;
        IF NEW.defait_le IS NOT NULL THEN
            RAISE EXCEPTION 'rapprochement : naît actif';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.etablissement_id <> OLD.etablissement_id OR NEW.compte_bancaire_id <> OLD.compte_bancaire_id
       OR NEW.mouvement_id <> OLD.mouvement_id OR NEW.ligne_id <> OLD.ligne_id OR NEW.mode <> OLD.mode OR NEW.score <> OLD.score
       OR NEW.rapproche_par_user_id <> OLD.rapproche_par_user_id OR NEW.rapproche_le <> OLD.rapproche_le THEN
        RAISE EXCEPTION 'rapprochement : seule la défaite se consigne';
    END IF;
    IF OLD.defait_le IS NOT NULL OR NEW.defait_le IS NULL THEN
        RAISE EXCEPTION 'rapprochement : défait une seule fois';
    END IF;
    IF EXISTS (SELECT 1 FROM public.ent_cg_etat_rapprochement s
                WHERE s.etablissement_id = OLD.etablissement_id AND s.compte_bancaire_id = OLD.compte_bancaire_id AND s.etat = 'signe'
                  AND s.mois IN (date_trunc('month', v_m.date_operation)::date, date_trunc('month', v_l.date_ecriture)::date)) THEN
        RAISE EXCEPTION 'rapprochement : mois signé, rapprochement figé';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_rapprochement_bancaire_garde ON public.ent_cg_rapprochement_bancaire;
CREATE TRIGGER ent_cg_rapprochement_bancaire_garde BEFORE INSERT OR UPDATE OR DELETE ON public.ent_cg_rapprochement_bancaire
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_rapprochement_garde();

-- Garde du mouvement : seules l'issue (état, motif, traitement) change ; « rapproché » exige que les lignes rapprochées somment au
-- montant du mouvement ; le retour à « à rapprocher » exige qu'il n'en reste aucune.
CREATE OR REPLACE FUNCTION public.ent_trg_cg_mouvement_garde() RETURNS trigger AS $$
DECLARE
    v_somme BIGINT;
    v_nb BIGINT;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'mouvement bancaire : en ajout seul';
    END IF;
    IF NEW.etablissement_id <> OLD.etablissement_id OR NEW.compte_bancaire_id <> OLD.compte_bancaire_id OR NEW.releve_id <> OLD.releve_id
       OR NEW.date_operation <> OLD.date_operation OR NEW.montant_centimes <> OLD.montant_centimes OR NEW.libelle <> OLD.libelle
       OR NEW.empreinte <> OLD.empreinte THEN
        RAISE EXCEPTION 'mouvement bancaire : seule l''issue du traitement change';
    END IF;
    SELECT COALESCE(sum(l.debit_centimes - l.credit_centimes), 0), count(*) INTO v_somme, v_nb
      FROM public.ent_cg_rapprochement_bancaire r
      JOIN public.ent_cg_ecriture_ligne l ON l.id = r.ligne_id
     WHERE r.etablissement_id = OLD.etablissement_id AND r.mouvement_id = OLD.id AND r.defait_le IS NULL;
    IF NEW.etat = 'rapproche' AND (v_nb = 0 OR v_somme <> NEW.montant_centimes) THEN
        RAISE EXCEPTION 'mouvement bancaire : les lignes rapprochées ne somment pas au montant du mouvement';
    END IF;
    IF NEW.etat <> 'rapproche' AND v_nb > 0 THEN
        RAISE EXCEPTION 'mouvement bancaire : des rapprochements actifs subsistent';
    END IF;
    IF OLD.etat <> 'a_rapprocher' AND NEW.etat <> 'a_rapprocher' AND OLD.etat <> NEW.etat THEN
        RAISE EXCEPTION 'mouvement bancaire : repasser par « à rapprocher »';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_mouvement_garde ON public.ent_cg_mouvement_bancaire;
CREATE TRIGGER ent_cg_mouvement_garde BEFORE UPDATE OR DELETE ON public.ent_cg_mouvement_bancaire
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_mouvement_garde();

-- État mensuel : un état signé est une pièce de clôture, immuable ; un état préparé se refait.
CREATE OR REPLACE FUNCTION public.ent_trg_cg_etat_rapprochement_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF OLD.etat = 'signe' THEN
            RAISE EXCEPTION 'état de rapprochement signé : pièce de clôture immuable';
        END IF;
        RETURN OLD;
    END IF;
    IF OLD.etat = 'signe' THEN
        RAISE EXCEPTION 'état de rapprochement signé : pièce de clôture immuable';
    END IF;
    IF NEW.compte_bancaire_id <> OLD.compte_bancaire_id OR NEW.mois <> OLD.mois THEN
        RAISE EXCEPTION 'état de rapprochement : compte et mois ne changent pas';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_etat_rapprochement_garde ON public.ent_cg_etat_rapprochement;
CREATE TRIGGER ent_cg_etat_rapprochement_garde BEFORE UPDATE OR DELETE ON public.ent_cg_etat_rapprochement
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_etat_rapprochement_garde();

DROP TRIGGER IF EXISTS ent_cg_compte_bancaire_garde ON public.ent_cg_compte_bancaire;
CREATE TRIGGER ent_cg_compte_bancaire_garde BEFORE INSERT OR UPDATE OR DELETE ON public.ent_cg_compte_bancaire
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_compte_bancaire_garde();

-- ───────────────────────── Caisse ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_cg_caisse (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 80),
    compte_id UUID NOT NULL,
    plafond_centimes BIGINT NOT NULL CHECK (plafond_centimes BETWEEN 0 AND 100000000),
    actif BOOLEAN NOT NULL DEFAULT true,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_caisse_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_caisse_compte_uq UNIQUE (etablissement_id, compte_id),
    CONSTRAINT ent_cg_caisse_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_caisse_compte_fk FOREIGN KEY (etablissement_id, compte_id)
        REFERENCES public.ent_cg_compte (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_cg_caisse_operation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    caisse_id UUID NOT NULL,
    date_operation DATE NOT NULL,
    sens TEXT NOT NULL CHECK (sens IN ('entree', 'sortie')),
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0 AND montant_centimes <= 100000000),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 200),
    piece_ref TEXT CHECK (piece_ref IS NULL OR length(btrim(piece_ref)) BETWEEN 1 AND 120),
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    annule_le TIMESTAMPTZ,
    annule_par_user_id UUID REFERENCES public.ent_user (id),
    motif_annulation TEXT CHECK (motif_annulation IS NULL OR length(btrim(motif_annulation)) BETWEEN 1 AND 200),
    CONSTRAINT ent_cg_caisse_operation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_caisse_operation_caisse_fk FOREIGN KEY (etablissement_id, caisse_id)
        REFERENCES public.ent_cg_caisse (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_caisse_operation_annulation_chk CHECK (
        (annule_le IS NULL) = (annule_par_user_id IS NULL) AND (annule_le IS NULL) = (motif_annulation IS NULL))
);
CREATE INDEX IF NOT EXISTS ent_cg_caisse_operation_caisse_idx ON public.ent_cg_caisse_operation (etablissement_id, caisse_id, date_operation);

CREATE TABLE IF NOT EXISTS public.ent_cg_caisse_comptage (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    caisse_id UUID NOT NULL,
    date_comptage DATE NOT NULL,
    solde_theorique_centimes BIGINT NOT NULL,
    solde_compte_centimes BIGINT NOT NULL CHECK (solde_compte_centimes >= 0),
    ecart_centimes BIGINT NOT NULL,
    motif_ecart TEXT CHECK (motif_ecart IS NULL OR length(btrim(motif_ecart)) BETWEEN 1 AND 200),
    fait_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    fait_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    verifie_par_user_id UUID REFERENCES public.ent_user (id),
    verifie_le TIMESTAMPTZ,
    CONSTRAINT ent_cg_caisse_comptage_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_caisse_comptage_caisse_fk FOREIGN KEY (etablissement_id, caisse_id)
        REFERENCES public.ent_cg_caisse (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_caisse_comptage_ecart_chk CHECK (ecart_centimes = solde_compte_centimes - solde_theorique_centimes),
    CONSTRAINT ent_cg_caisse_comptage_motif_chk CHECK (ecart_centimes = 0 OR motif_ecart IS NOT NULL),
    CONSTRAINT ent_cg_caisse_comptage_verifie_chk CHECK ((verifie_le IS NULL) = (verifie_par_user_id IS NULL)),
    -- R-CG23 : qui compte ne vérifie pas.
    CONSTRAINT ent_cg_caisse_comptage_separation_chk CHECK (verifie_par_user_id IS NULL OR verifie_par_user_id <> fait_par_user_id)
);

CREATE OR REPLACE FUNCTION public.ent_trg_cg_caisse_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION '% : en ajout seul', TG_TABLE_NAME;
    END IF;
    IF TG_TABLE_NAME = 'ent_cg_caisse_operation' THEN
        IF NEW.caisse_id <> OLD.caisse_id OR NEW.date_operation <> OLD.date_operation OR NEW.sens <> OLD.sens
           OR NEW.montant_centimes <> OLD.montant_centimes OR NEW.libelle <> OLD.libelle OR OLD.annule_le IS NOT NULL THEN
            RAISE EXCEPTION 'opération de caisse : seule l''annulation se consigne, une fois';
        END IF;
    ELSIF TG_TABLE_NAME = 'ent_cg_caisse_comptage' THEN
        IF NEW.caisse_id <> OLD.caisse_id OR NEW.solde_theorique_centimes <> OLD.solde_theorique_centimes
           OR NEW.solde_compte_centimes <> OLD.solde_compte_centimes OR NEW.fait_par_user_id <> OLD.fait_par_user_id
           OR OLD.verifie_le IS NOT NULL THEN
            RAISE EXCEPTION 'comptage de caisse : seule la vérification se consigne, une fois';
        END IF;
    ELSIF TG_TABLE_NAME = 'ent_cg_caisse' THEN
        IF NEW.compte_id <> OLD.compte_id OR NEW.entite_id <> OLD.entite_id THEN
            RAISE EXCEPTION 'caisse : compte et entité ne changent pas';
        END IF;
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_caisse_operation_garde ON public.ent_cg_caisse_operation;
CREATE TRIGGER ent_cg_caisse_operation_garde BEFORE UPDATE OR DELETE ON public.ent_cg_caisse_operation
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_caisse_garde();
DROP TRIGGER IF EXISTS ent_cg_caisse_comptage_garde ON public.ent_cg_caisse_comptage;
CREATE TRIGGER ent_cg_caisse_comptage_garde BEFORE UPDATE OR DELETE ON public.ent_cg_caisse_comptage
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_caisse_garde();
DROP TRIGGER IF EXISTS ent_cg_caisse_garde ON public.ent_cg_caisse;
CREATE TRIGGER ent_cg_caisse_garde BEFORE UPDATE OR DELETE ON public.ent_cg_caisse
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_caisse_garde();

-- Le compte d'une caisse est un compte 53… de la même entité.
CREATE OR REPLACE FUNCTION public.ent_trg_cg_caisse_compte() RETURNS trigger AS $$
DECLARE
    v_c RECORD;
BEGIN
    SELECT c.numero, c.entite_id, c.actif INTO v_c FROM public.ent_cg_compte c
     WHERE c.etablissement_id = NEW.etablissement_id AND c.id = NEW.compte_id;
    IF v_c.numero IS NULL OR v_c.numero NOT LIKE '53%' OR v_c.entite_id <> NEW.entite_id OR NOT v_c.actif THEN
        RAISE EXCEPTION 'caisse : un compte 53 actif de la même entité est requis';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_caisse_compte_garde ON public.ent_cg_caisse;
CREATE TRIGGER ent_cg_caisse_compte_garde BEFORE INSERT ON public.ent_cg_caisse
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_caisse_compte();

-- ───────────────────────── Prévisions manuelles ─────────────────────────
-- Ce que la comptabilité ne sait pas encore (paie agrégée, subvention attendue, impôt, emprunt) : une ligne datée et signée.
CREATE TABLE IF NOT EXISTS public.ent_cg_prevision (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    date_prevue DATE NOT NULL,
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes <> 0 AND montant_centimes BETWEEN -1000000000000 AND 1000000000000),
    nature TEXT NOT NULL CHECK (nature IN ('paie', 'subvention', 'impot', 'emprunt', 'autre')),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 160),
    retiree_le TIMESTAMPTZ,
    retiree_par_user_id UUID REFERENCES public.ent_user (id),
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_prevision_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_prevision_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_prevision_retrait_chk CHECK ((retiree_le IS NULL) = (retiree_par_user_id IS NULL))
);
CREATE INDEX IF NOT EXISTS ent_cg_prevision_date_idx ON public.ent_cg_prevision (etablissement_id, date_prevue);

CREATE OR REPLACE FUNCTION public.ent_trg_cg_prevision_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'prévision : se retire, ne se supprime pas';
    END IF;
    IF NEW.date_prevue <> OLD.date_prevue OR NEW.montant_centimes <> OLD.montant_centimes OR NEW.nature <> OLD.nature
       OR NEW.libelle <> OLD.libelle OR OLD.retiree_le IS NOT NULL THEN
        RAISE EXCEPTION 'prévision : seul le retrait se consigne, une fois';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_prevision_garde ON public.ent_cg_prevision;
CREATE TRIGGER ent_cg_prevision_garde BEFORE UPDATE OR DELETE ON public.ent_cg_prevision
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_prevision_garde();

SELECT ent_rls_poser(ARRAY['ent_cg_compte_bancaire', 'ent_cg_releve', 'ent_cg_mouvement_bancaire', 'ent_cg_rapprochement_bancaire',
                           'ent_cg_etat_rapprochement', 'ent_cg_caisse', 'ent_cg_caisse_operation', 'ent_cg_caisse_comptage',
                           'ent_cg_prevision']);

-- Gestes de la trésorerie : ajoutés à la liste fermée du journal, sans retirer ceux que d'autres lots y ont posés (la liste courante est
-- relue dans la contrainte, puis complétée).
DO $$
DECLARE
    v_def TEXT;
    v_actions TEXT[];
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO v_def FROM pg_constraint c
     WHERE c.conrelid = 'public.ent_cg_geste'::regclass AND c.conname = 'ent_cg_geste_action_check';
    SELECT COALESCE(array_agg(DISTINCT m[1]), ARRAY[]::TEXT[]) INTO v_actions
      FROM regexp_matches(COALESCE(v_def, ''), '([a-z][a-z0-9]*_[a-z_0-9]+)', 'g') AS m;
    v_actions := v_actions || ARRAY['compte_bancaire_cree', 'compte_bancaire_desactive', 'releve_importe', 'rapprochement_auto',
                                    'rapprochement_manuel', 'rapprochement_defait', 'mouvement_ignore', 'mouvement_rouvert',
                                    'etat_rapprochement_prepare', 'etat_rapprochement_signe', 'caisse_creee', 'caisse_operation',
                                    'caisse_operation_annulee', 'caisse_comptage', 'caisse_comptage_verifie', 'prevision_saisie',
                                    'prevision_retiree'];
    ALTER TABLE public.ent_cg_geste DROP CONSTRAINT IF EXISTS ent_cg_geste_action_check;
    EXECUTE format('ALTER TABLE public.ent_cg_geste ADD CONSTRAINT ent_cg_geste_action_check CHECK (action = ANY (%L::text[]))',
                   (SELECT array_agg(DISTINCT a) FROM unnest(v_actions) AS a));
END
$$;
