-- 2972 — Socle 48 (comptabilité), lot CG7a : lots de paiement fournisseurs (`48_COMPTABILITE.md` §11.5, R-CG23, R-CG26, R-CG47).
-- Compte débiteur scellé, lot de virement (composé par un préparateur, validé par une autre personne, par une troisième au-delà du
-- seuil de lot), fichier SEPA pain.001 scellé et figé (le re-téléchargement rend le même fichier), remise qui crée les paiements et
-- leurs écritures de banque. Un lot « généré » n'est JAMAIS « payé » : seule la remise paie. Montants en centimes, aucune colonne JSON
-- ni BYTEA (D-036). Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_cg_virement_emetteur (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 80),
    iban_chiffre TEXT NOT NULL,
    bic_chiffre TEXT,
    titulaire_chiffre TEXT NOT NULL,
    iban_masque TEXT NOT NULL CHECK (length(iban_masque) BETWEEN 4 AND 40),
    actif BOOLEAN NOT NULL DEFAULT true,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_virement_emetteur_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_virement_emetteur_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_cg_virement_emetteur_actif_uq ON public.ent_cg_virement_emetteur (etablissement_id, entite_id) WHERE actif;

CREATE TABLE IF NOT EXISTS public.ent_cg_lot_paiement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    numero TEXT NOT NULL CHECK (numero ~ '^LP-[0-9]{4}-[0-9]{5,}$'),
    emetteur_id UUID NOT NULL,
    etat TEXT NOT NULL DEFAULT 'brouillon' CHECK (etat IN ('brouillon', 'a_valider', 'valide', 'genere', 'remis', 'annule')),
    date_execution DATE NOT NULL,
    total_centimes BIGINT NOT NULL CHECK (total_centimes > 0),
    nb_paiements INTEGER NOT NULL CHECK (nb_paiements BETWEEN 1 AND 1000),
    -- Fixé à la soumission : le total dépasse le seuil de lot, une seconde validation (direction) est requise.
    double_validation BOOLEAN NOT NULL DEFAULT false,
    prepare_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    prepare_le TIMESTAMPTZ NOT NULL,
    soumis_le TIMESTAMPTZ,
    valide_1_par_user_id UUID REFERENCES public.ent_user (id),
    valide_1_le TIMESTAMPTZ,
    valide_2_par_user_id UUID REFERENCES public.ent_user (id),
    valide_2_le TIMESTAMPTZ,
    genere_par_user_id UUID REFERENCES public.ent_user (id),
    genere_le TIMESTAMPTZ,
    -- Identifiants et date de création du message : fixés une fois pour que le fichier se retélécharge à l'identique.
    message_id TEXT CHECK (message_id IS NULL OR message_id ~ '^[A-Za-z0-9-]{1,35}$'),
    cree_dt_tm TEXT CHECK (cree_dt_tm IS NULL OR cree_dt_tm ~ '^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}$'),
    fichier_chiffre TEXT,
    fichier_sha256 TEXT CHECK (fichier_sha256 IS NULL OR fichier_sha256 ~ '^[0-9a-f]{64}$'),
    remis_par_user_id UUID REFERENCES public.ent_user (id),
    remis_le TIMESTAMPTZ,
    reference_remise TEXT CHECK (reference_remise IS NULL OR length(btrim(reference_remise)) BETWEEN 1 AND 80),
    annule_motif TEXT CHECK (annule_motif IS NULL OR length(btrim(annule_motif)) BETWEEN 1 AND 300),
    annule_par_user_id UUID REFERENCES public.ent_user (id),
    annule_le TIMESTAMPTZ,
    -- Posé à la restauration d'une sauvegarde : un lot validé ou généré n'est jamais rejoué tel quel.
    neutralise BOOLEAN NOT NULL DEFAULT false,
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_lot_paiement_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_lot_paiement_numero_uq UNIQUE (etablissement_id, entite_id, numero),
    CONSTRAINT ent_cg_lot_paiement_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_lot_paiement_emetteur_fk FOREIGN KEY (etablissement_id, emetteur_id)
        REFERENCES public.ent_cg_virement_emetteur (etablissement_id, id) ON DELETE RESTRICT,
    -- R-CG23 : le préparateur ne valide pas son lot ; la seconde validation est celle d'une troisième personne.
    CONSTRAINT ent_cg_lot_paiement_valide_1_chk CHECK (valide_1_par_user_id IS NULL OR valide_1_par_user_id <> prepare_par_user_id),
    CONSTRAINT ent_cg_lot_paiement_valide_2_chk CHECK (valide_2_par_user_id IS NULL
        OR (valide_2_par_user_id <> prepare_par_user_id AND valide_2_par_user_id IS DISTINCT FROM valide_1_par_user_id)),
    CONSTRAINT ent_cg_lot_paiement_valide_ordre_chk CHECK (valide_2_par_user_id IS NULL OR valide_1_par_user_id IS NOT NULL),
    CONSTRAINT ent_cg_lot_paiement_valide_etat_chk CHECK (etat NOT IN ('valide', 'genere', 'remis') OR valide_1_par_user_id IS NOT NULL),
    CONSTRAINT ent_cg_lot_paiement_double_chk CHECK (etat NOT IN ('valide', 'genere', 'remis') OR NOT double_validation OR valide_2_par_user_id IS NOT NULL),
    CONSTRAINT ent_cg_lot_paiement_fichier_chk CHECK (etat NOT IN ('genere', 'remis') OR (fichier_chiffre IS NOT NULL AND fichier_sha256 IS NOT NULL AND message_id IS NOT NULL)),
    CONSTRAINT ent_cg_lot_paiement_remise_chk CHECK ((etat = 'remis') = (remis_le IS NOT NULL)),
    CONSTRAINT ent_cg_lot_paiement_annulation_chk CHECK ((etat = 'annule') = (annule_motif IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS ent_cg_lot_paiement_etat_idx ON public.ent_cg_lot_paiement (etablissement_id, etat, date_execution);

CREATE OR REPLACE FUNCTION public.ent_trg_cg_lot_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'lot de paiement : jamais supprimé (annulé avec motif)';
    END IF;
    IF NEW.numero <> OLD.numero OR NEW.entite_id <> OLD.entite_id OR NEW.emetteur_id <> OLD.emetteur_id OR NEW.date_execution <> OLD.date_execution
       OR NEW.total_centimes <> OLD.total_centimes OR NEW.nb_paiements <> OLD.nb_paiements OR NEW.prepare_par_user_id <> OLD.prepare_par_user_id THEN
        RAISE EXCEPTION 'lot de paiement : numéro, compte, date, montants et préparateur ne changent pas';
    END IF;
    IF OLD.fichier_chiffre IS NOT NULL AND (NEW.fichier_chiffre IS DISTINCT FROM OLD.fichier_chiffre OR NEW.fichier_sha256 IS DISTINCT FROM OLD.fichier_sha256
       OR NEW.message_id IS DISTINCT FROM OLD.message_id OR NEW.cree_dt_tm IS DISTINCT FROM OLD.cree_dt_tm) THEN
        RAISE EXCEPTION 'lot de paiement : le fichier généré est figé';
    END IF;
    IF OLD.etat IN ('remis', 'annule') AND NEW.etat <> OLD.etat THEN
        RAISE EXCEPTION 'lot de paiement : état % définitif', OLD.etat;
    END IF;
    IF NOT (NEW.etat = OLD.etat
         OR (OLD.etat = 'brouillon' AND NEW.etat IN ('a_valider', 'annule'))
         OR (OLD.etat = 'a_valider' AND NEW.etat IN ('valide', 'brouillon', 'annule'))
         OR (OLD.etat = 'valide' AND NEW.etat IN ('genere', 'annule'))
         OR (OLD.etat = 'genere' AND NEW.etat IN ('remis', 'annule'))) THEN
        RAISE EXCEPTION 'lot de paiement : transition % vers % refusée', OLD.etat, NEW.etat;
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_lot_garde ON public.ent_cg_lot_paiement;
CREATE TRIGGER ent_cg_lot_garde BEFORE UPDATE OR DELETE ON public.ent_cg_lot_paiement
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_lot_garde();

CREATE TABLE IF NOT EXISTS public.ent_cg_lot_paiement_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lot_id UUID NOT NULL,
    rang INTEGER NOT NULL CHECK (rang BETWEEN 1 AND 1000),
    facture_id UUID NOT NULL,
    fournisseur_id UUID NOT NULL,
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0),
    -- IBAN validé utilisé (jamais l'IBAN imprimé sur la facture, R-CG26) : sa ligne bancaire et son empreinte.
    banque_id UUID NOT NULL,
    iban_empreinte TEXT NOT NULL CHECK (length(iban_empreinte) BETWEEN 16 AND 128),
    end_to_end_id TEXT NOT NULL CHECK (end_to_end_id ~ '^[A-Za-z0-9-]{1,35}$'),
    CONSTRAINT ent_cg_lot_paiement_ligne_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_lot_paiement_ligne_rang_uq UNIQUE (etablissement_id, lot_id, rang),
    CONSTRAINT ent_cg_lot_paiement_ligne_e2e_uq UNIQUE (etablissement_id, end_to_end_id),
    CONSTRAINT ent_cg_lot_paiement_ligne_lot_fk FOREIGN KEY (etablissement_id, lot_id)
        REFERENCES public.ent_cg_lot_paiement (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_lot_paiement_ligne_facture_fk FOREIGN KEY (etablissement_id, facture_id)
        REFERENCES public.ent_cg_facture_fournisseur (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_lot_paiement_ligne_fournisseur_fk FOREIGN KEY (etablissement_id, fournisseur_id)
        REFERENCES public.ent_cg_fournisseur (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_lot_paiement_ligne_banque_fk FOREIGN KEY (etablissement_id, banque_id)
        REFERENCES public.ent_cg_fournisseur_banque (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_cg_lot_paiement_ligne_facture_idx ON public.ent_cg_lot_paiement_ligne (etablissement_id, facture_id);
-- Les lignes d'un lot ne changent pas ; un lot annulé garde les siennes (la facture redevient payable par la lecture de l'état du lot).
DROP TRIGGER IF EXISTS ent_cg_lot_paiement_ligne_ajout_seul ON public.ent_cg_lot_paiement_ligne;
CREATE TRIGGER ent_cg_lot_paiement_ligne_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_lot_paiement_ligne
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_ajout_seul();

-- Paiements : créés à la remise du lot, en ajout seul, chacun avec son écriture de banque.
CREATE TABLE IF NOT EXISTS public.ent_cg_paiement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lot_id UUID NOT NULL,
    ligne_id UUID NOT NULL,
    facture_id UUID NOT NULL,
    fournisseur_id UUID NOT NULL,
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0),
    date_paiement DATE NOT NULL,
    ecriture_id UUID NOT NULL,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_cg_paiement_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_paiement_ligne_uq UNIQUE (etablissement_id, ligne_id),
    CONSTRAINT ent_cg_paiement_lot_fk FOREIGN KEY (etablissement_id, lot_id)
        REFERENCES public.ent_cg_lot_paiement (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_paiement_ligne_fk FOREIGN KEY (etablissement_id, ligne_id)
        REFERENCES public.ent_cg_lot_paiement_ligne (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_paiement_facture_fk FOREIGN KEY (etablissement_id, facture_id)
        REFERENCES public.ent_cg_facture_fournisseur (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_paiement_ecriture_fk FOREIGN KEY (etablissement_id, ecriture_id)
        REFERENCES public.ent_cg_ecriture (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_cg_paiement_facture_idx ON public.ent_cg_paiement (etablissement_id, facture_id);
DROP TRIGGER IF EXISTS ent_cg_paiement_ajout_seul ON public.ent_cg_paiement;
CREATE TRIGGER ent_cg_paiement_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_paiement
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_cg_virement_emetteur', 'ent_cg_lot_paiement', 'ent_cg_lot_paiement_ligne', 'ent_cg_paiement']);

DO $$
DECLARE
    v_def TEXT;
    v_actions TEXT[];
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO v_def FROM pg_constraint c
     WHERE c.conrelid = 'public.ent_cg_geste'::regclass AND c.conname = 'ent_cg_geste_action_check';
    SELECT COALESCE(array_agg(DISTINCT m[1]), ARRAY[]::TEXT[]) INTO v_actions
      FROM regexp_matches(COALESCE(v_def, ''), '([a-z][a-z0-9]*_[a-z_0-9]+)', 'g') AS m;
    v_actions := v_actions || ARRAY['virement_emetteur_defini', 'lot_paiement_prepare', 'lot_paiement_soumis', 'lot_paiement_valide',
                                    'lot_paiement_genere', 'lot_paiement_telecharge', 'lot_paiement_remis', 'lot_paiement_annule'];
    ALTER TABLE public.ent_cg_geste DROP CONSTRAINT IF EXISTS ent_cg_geste_action_check;
    EXECUTE format('ALTER TABLE public.ent_cg_geste ADD CONSTRAINT ent_cg_geste_action_check CHECK (action = ANY (%L::text[]))',
                   (SELECT array_agg(DISTINCT a) FROM unnest(v_actions) AS a));
END
$$;
