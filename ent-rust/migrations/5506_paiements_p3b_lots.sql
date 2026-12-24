-- 5506 — Socle 25 (paiements), lot P3b « préparation et fichier du lot de prélèvements » (`25_PAIEMENTS.md` §7.4 ; R-P6, R-P9 ;
-- S-173, S-174). Aucun JSON, aucun CASCADE, RLS.
--
-- Un lot (`ent_pay_lot`) rassemble les prélèvements d'un mois pour un créancier. Ses lignes (`ent_pay_lot_ligne`) et ses
-- écartés expliqués (`ent_pay_lot_ecarte`) sont figés à la préparation : un lot validé ne se modifie pas, il s'annule et se
-- refait. Le fichier pain.008 est consigné (`ent_pay_remise` : empreinte, version du schéma) ; le statut `remis` n'est posé que
-- par le geste de remise, jamais par la génération.

ALTER TABLE public.ent_fac_sepa_prelevement ADD COLUMN IF NOT EXISTS lot_id UUID;
CREATE INDEX IF NOT EXISTS ent_fac_sepa_prelevement_lot_idx2 ON public.ent_fac_sepa_prelevement (etablissement_id, lot_id) WHERE lot_id IS NOT NULL;

CREATE TABLE IF NOT EXISTS public.ent_pay_lot (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    numero BIGINT NOT NULL CHECK (numero >= 1),
    serie TEXT NOT NULL CHECK (length(serie) BETWEEN 1 AND 40),
    creancier_id UUID NOT NULL,
    mois DATE NOT NULL CHECK (extract(day FROM mois) = 1),
    statut TEXT NOT NULL DEFAULT 'prepare' CHECK (statut IN ('prepare', 'attente_seconde_validation', 'valide', 'remis', 'execute', 'annule')),
    nb_lignes INTEGER NOT NULL CHECK (nb_lignes >= 0),
    total_centimes BIGINT NOT NULL CHECK (total_centimes >= 0),
    nb_ecartes INTEGER NOT NULL DEFAULT 0 CHECK (nb_ecartes >= 0),
    -- Contrôle figé à la préparation (comparaison au mois précédent, premières présentations, hors norme).
    mois_precedent_total_centimes BIGINT,
    mois_precedent_nb INTEGER,
    premieres_presentations INTEGER NOT NULL DEFAULT 0,
    representations INTEGER NOT NULL DEFAULT 0,
    montants_hors_norme INTEGER NOT NULL DEFAULT 0,
    -- Seuil de seconde validation en vigueur à la préparation (S-173).
    seuil_seconde_validation_centimes BIGINT NOT NULL,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    valide_1_par UUID,
    valide_1_le TIMESTAMPTZ,
    valide_2_par UUID,
    valide_2_le TIMESTAMPTZ,
    annule_par UUID,
    annule_le TIMESTAMPTZ,
    annule_motif TEXT CHECK (annule_motif IS NULL OR length(annule_motif) <= 300),
    executee_le TIMESTAMPTZ,
    CONSTRAINT ent_pay_lot_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_pay_lot_numero_uq UNIQUE (etablissement_id, numero),
    CONSTRAINT ent_pay_lot_creancier_fk FOREIGN KEY (etablissement_id, creancier_id)
        REFERENCES public.ent_pay_creancier (etablissement_id, id),
    CONSTRAINT ent_pay_lot_valide_2_chk CHECK (valide_2_par IS NULL OR (valide_1_par IS NOT NULL AND valide_2_par <> valide_1_par)),
    CONSTRAINT ent_pay_lot_valide_chk CHECK (statut NOT IN ('valide', 'remis', 'execute') OR valide_1_par IS NOT NULL),
    CONSTRAINT ent_pay_lot_annule_chk CHECK (statut <> 'annule' OR (annule_par IS NOT NULL AND annule_motif IS NOT NULL))
);
-- Un seul lot vivant par créancier-série et par mois : pour refaire un lot, on annule le précédent.
CREATE UNIQUE INDEX IF NOT EXISTS ent_pay_lot_mois_uq ON public.ent_pay_lot (etablissement_id, serie, mois) WHERE statut <> 'annule';

CREATE TABLE IF NOT EXISTS public.ent_pay_lot_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lot_id UUID NOT NULL,
    ordre INTEGER NOT NULL CHECK (ordre >= 1),
    prelevement_id UUID NOT NULL REFERENCES public.ent_fac_sepa_prelevement (id),
    echeance_id UUID NOT NULL,
    facture_id UUID NOT NULL,
    foyer_id UUID NOT NULL,
    mandat_id UUID NOT NULL,
    mandat_version INTEGER NOT NULL CHECK (mandat_version >= 1),
    prenotification_id UUID NOT NULL,
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0),
    date_execution DATE NOT NULL,
    sequence TEXT NOT NULL CHECK (sequence IN ('FRST', 'RCUR')),
    presentation SMALLINT NOT NULL CHECK (presentation >= 1),
    avenant BOOLEAN NOT NULL DEFAULT false,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_pay_lot_ligne_lot_fk FOREIGN KEY (etablissement_id, lot_id) REFERENCES public.ent_pay_lot (etablissement_id, id),
    CONSTRAINT ent_pay_lot_ligne_uq UNIQUE (etablissement_id, lot_id, prelevement_id),
    CONSTRAINT ent_pay_lot_ligne_ordre_uq UNIQUE (etablissement_id, lot_id, ordre)
);

CREATE TABLE IF NOT EXISTS public.ent_pay_lot_ecarte (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lot_id UUID NOT NULL,
    foyer_id UUID NOT NULL,
    facture_id UUID,
    echeance_id UUID,
    code TEXT NOT NULL CHECK (code IN ('paiement_manuel', 'mandat_absent', 'mandat_suspendu', 'mandat_caduc', 'mandat_autre_creancier',
        'plan_apurement', 'dossier_suspendu', 'sans_prenotification', 'prenotification_inadaptee', 'deja_presentee',
        'date_trop_proche', 'prelevement_historique')),
    motif TEXT NOT NULL CHECK (length(motif) BETWEEN 1 AND 300),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_pay_lot_ecarte_lot_fk FOREIGN KEY (etablissement_id, lot_id) REFERENCES public.ent_pay_lot (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_pay_remise (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lot_id UUID NOT NULL,
    nom_fichier TEXT NOT NULL CHECK (length(nom_fichier) BETWEEN 1 AND 120),
    msg_id TEXT NOT NULL CHECK (length(msg_id) BETWEEN 1 AND 35),
    -- Date-heure écrite dans le fichier (`CreDtTm`) : le fichier se régénère à l'identique.
    fichier_cree_le TIMESTAMP NOT NULL,
    sha256 TEXT NOT NULL CHECK (sha256 ~ '^[0-9a-f]{64}$'),
    nb_transactions INTEGER NOT NULL CHECK (nb_transactions >= 1),
    somme_centimes BIGINT NOT NULL CHECK (somme_centimes > 0),
    schema_version TEXT NOT NULL CHECK (length(schema_version) <= 40),
    controle TEXT NOT NULL CHECK (length(controle) <= 120),
    genere_par UUID NOT NULL,
    genere_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    remis_par UUID,
    remis_le TIMESTAMPTZ,
    mode TEXT CHECK (mode IS NULL OR mode IN ('portail', 'ebics')),
    reference_depot TEXT CHECK (reference_depot IS NULL OR length(reference_depot) <= 120),
    CONSTRAINT ent_pay_remise_lot_fk FOREIGN KEY (etablissement_id, lot_id) REFERENCES public.ent_pay_lot (etablissement_id, id),
    CONSTRAINT ent_pay_remise_lot_uq UNIQUE (etablissement_id, lot_id),
    CONSTRAINT ent_pay_remise_remis_chk CHECK ((remis_le IS NULL AND remis_par IS NULL AND mode IS NULL) OR (remis_le IS NOT NULL AND remis_par IS NOT NULL AND mode IS NOT NULL))
);

-- ── Gardes ──────────────────────────────────────────────────────────────────────────────────────────────────────
-- Lignes et écartés : on n'y écrit que pendant la préparation ; jamais de modification ni de suppression.
CREATE OR REPLACE FUNCTION public.ent_pay_lot_enfant_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE v_statut TEXT;
BEGIN
    IF TG_OP <> 'INSERT' THEN
        RAISE EXCEPTION '% : ajout seul (un lot validé se refait, il ne se modifie pas)', TG_TABLE_NAME USING ERRCODE = '23514';
    END IF;
    SELECT statut INTO v_statut FROM public.ent_pay_lot WHERE etablissement_id = NEW.etablissement_id AND id = NEW.lot_id;
    IF v_statut IS DISTINCT FROM 'prepare' THEN
        RAISE EXCEPTION '% : le lot n''est plus en préparation', TG_TABLE_NAME USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_pay_lot_ligne_garde_trg ON public.ent_pay_lot_ligne;
CREATE TRIGGER ent_pay_lot_ligne_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_pay_lot_ligne
    FOR EACH ROW EXECUTE FUNCTION public.ent_pay_lot_enfant_garde();
DROP TRIGGER IF EXISTS ent_pay_lot_ecarte_garde_trg ON public.ent_pay_lot_ecarte;
CREATE TRIGGER ent_pay_lot_ecarte_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_pay_lot_ecarte
    FOR EACH ROW EXECUTE FUNCTION public.ent_pay_lot_enfant_garde();

-- Lot : ses chiffres sont figés dès la création ; seules les étapes (validation, annulation, exécution) avancent, dans l'ordre.
CREATE OR REPLACE FUNCTION public.ent_pay_lot_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_pay_lot : suppression interdite' USING ERRCODE = '23514';
    END IF;
    IF NEW.numero <> OLD.numero OR NEW.serie <> OLD.serie OR NEW.creancier_id <> OLD.creancier_id OR NEW.mois <> OLD.mois
       OR NEW.total_centimes <> OLD.total_centimes OR NEW.nb_lignes <> OLD.nb_lignes OR NEW.nb_ecartes <> OLD.nb_ecartes
       OR NEW.seuil_seconde_validation_centimes <> OLD.seuil_seconde_validation_centimes OR NEW.cree_par <> OLD.cree_par THEN
        RAISE EXCEPTION 'ent_pay_lot : un lot ne se modifie pas (il s''annule et se refait)' USING ERRCODE = '23514';
    END IF;
    IF OLD.statut IN ('annule', 'execute') AND NEW.statut <> OLD.statut THEN
        RAISE EXCEPTION 'ent_pay_lot : un lot % ne change plus d''état', OLD.statut USING ERRCODE = '23514';
    END IF;
    IF NEW.statut <> OLD.statut AND NOT (
           (OLD.statut = 'prepare' AND NEW.statut IN ('attente_seconde_validation', 'valide', 'annule'))
        OR (OLD.statut = 'attente_seconde_validation' AND NEW.statut IN ('valide', 'annule'))
        OR (OLD.statut = 'valide' AND NEW.statut IN ('remis', 'annule'))
        OR (OLD.statut = 'remis' AND NEW.statut = 'execute')) THEN
        RAISE EXCEPTION 'ent_pay_lot : passage de % à % refusé', OLD.statut, NEW.statut USING ERRCODE = '23514';
    END IF;
    IF OLD.valide_1_par IS NOT NULL AND NEW.valide_1_par IS DISTINCT FROM OLD.valide_1_par THEN
        RAISE EXCEPTION 'ent_pay_lot : la première validation ne se modifie pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.valide_2_par IS NOT NULL AND NEW.valide_2_par IS DISTINCT FROM OLD.valide_2_par THEN
        RAISE EXCEPTION 'ent_pay_lot : la seconde validation ne se modifie pas' USING ERRCODE = '23514';
    END IF;
    -- Seconde validation obligatoire au-delà du seuil (S-173) : le lot ne devient pas valide sans elle.
    IF NEW.statut IN ('valide', 'remis', 'execute') AND OLD.statut = 'prepare' AND NEW.total_centimes > NEW.seuil_seconde_validation_centimes THEN
        RAISE EXCEPTION 'ent_pay_lot : seconde validation obligatoire au-delà du seuil' USING ERRCODE = '23514';
    END IF;
    IF NEW.statut = 'valide' AND OLD.statut = 'attente_seconde_validation' AND NEW.valide_2_par IS NULL THEN
        RAISE EXCEPTION 'ent_pay_lot : seconde validation absente' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_pay_lot_garde_trg ON public.ent_pay_lot;
CREATE TRIGGER ent_pay_lot_garde_trg BEFORE UPDATE OR DELETE ON public.ent_pay_lot
    FOR EACH ROW EXECUTE FUNCTION public.ent_pay_lot_garde();

-- Remise : le fichier consigné ne change pas ; seule la remise (une fois) s'y ajoute.
CREATE OR REPLACE FUNCTION public.ent_pay_remise_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_pay_remise : suppression interdite' USING ERRCODE = '23514';
    END IF;
    IF NEW.sha256 <> OLD.sha256 OR NEW.nom_fichier <> OLD.nom_fichier OR NEW.msg_id <> OLD.msg_id OR NEW.lot_id <> OLD.lot_id
       OR NEW.fichier_cree_le <> OLD.fichier_cree_le OR NEW.somme_centimes <> OLD.somme_centimes THEN
        RAISE EXCEPTION 'ent_pay_remise : le fichier consigné ne change pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.remis_le IS NOT NULL AND (NEW.remis_le IS DISTINCT FROM OLD.remis_le OR NEW.remis_par IS DISTINCT FROM OLD.remis_par) THEN
        RAISE EXCEPTION 'ent_pay_remise : la remise est définitive' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_pay_remise_garde_trg ON public.ent_pay_remise;
CREATE TRIGGER ent_pay_remise_garde_trg BEFORE UPDATE OR DELETE ON public.ent_pay_remise
    FOR EACH ROW EXECUTE FUNCTION public.ent_pay_remise_garde();

-- R-P9 et R-P6 en base, pour les prélèvements d'un lot : le mandat doit être utilisable (corps de 5504) ; un prélèvement de lot
-- ne naît qu'avec une pré-notification prouvée ; il ne part (`exporte`) que si le lot est validé et son fichier remis.
CREATE OR REPLACE FUNCTION public.ent_fac_sepa_prelevement_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE v_lot TEXT;
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NOT public.ent_fin_mandat_utilisable(NEW.etablissement_id, NEW.mandat_id) THEN
            RAISE EXCEPTION 'prélèvement refusé : le mandat % n''est pas utilisable (statut ou payeur)', NEW.mandat_id
                USING ERRCODE = 'restrict_violation';
        END IF;
        IF NEW.lot_id IS NOT NULL AND (NEW.echeance_id IS NULL
           OR public.ent_pay_echeance_prenotifiee(NEW.etablissement_id, NEW.echeance_id, NEW.date_execution, NEW.montant_centimes) IS NULL) THEN
            RAISE EXCEPTION 'prélèvement de lot refusé : aucune pré-notification prouvée ne le couvre (échéance %)', NEW.echeance_id
                USING ERRCODE = 'restrict_violation';
        END IF;
        RETURN NEW;
    END IF;
    -- R-P6 : on n'exporte (prevu -> exporte) que ce qui a été pré-notifié.
    IF NEW.statut = 'exporte' AND OLD.statut <> 'exporte' THEN
        IF NEW.prenotification_id IS NULL THEN
            RAISE EXCEPTION 'prélèvement % : export refusé sans pré-notification', OLD.id USING ERRCODE = 'restrict_violation';
        END IF;
        IF NEW.lot_id IS NOT NULL THEN
            SELECT statut INTO v_lot FROM public.ent_pay_lot WHERE etablissement_id = NEW.etablissement_id AND id = NEW.lot_id;
            IF v_lot IS DISTINCT FROM 'valide' THEN
                RAISE EXCEPTION 'prélèvement % : le lot n''est pas validé', OLD.id USING ERRCODE = 'restrict_violation';
            END IF;
        END IF;
    END IF;
    IF NEW.lot_id IS DISTINCT FROM OLD.lot_id THEN
        RAISE EXCEPTION 'prélèvement % : le lot ne change pas', OLD.id USING ERRCODE = 'restrict_violation';
    END IF;
    RETURN NEW;
END
$$;

SELECT public.ent_rls_poser(ARRAY['ent_pay_lot', 'ent_pay_lot_ligne', 'ent_pay_lot_ecarte', 'ent_pay_remise']);
