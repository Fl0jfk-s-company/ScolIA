-- 2992 — Socle 48 (comptabilité), lot CG4b (suite) : régie d'avances (`48_COMPTABILITE.md` CGA-170, CGA-187, S-4815).
-- Une régie = une avance consentie à un régisseur désigné pour de petites dépenses (plafond par dépense, S-4815), chaque dépense devant
-- être justifiée (photo du ticket) dans le délai de la régie, 48 h par défaut (CGA-187). Les mouvements d'avance et les dépenses se
-- comptabilisent (543 « régie d'avances » / 512 banque ; charge / 543 à la validation de la dépense). Aucune suppression : une dépense
-- se refuse ou s'annule avec un motif. Montants en centimes, aucune colonne JSON ni BYTEA (D-036). Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_cg_regie (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    code TEXT NOT NULL CHECK (code ~ '^[A-Z0-9][A-Z0-9-]{0,19}$'),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 120),
    regisseur_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    plafond_avance_centimes BIGINT NOT NULL CHECK (plafond_avance_centimes > 0),
    plafond_depense_centimes BIGINT NOT NULL CHECK (plafond_depense_centimes > 0),
    delai_justificatif_heures INTEGER NOT NULL DEFAULT 48 CHECK (delai_justificatif_heures BETWEEN 1 AND 720),
    etat TEXT NOT NULL DEFAULT 'active' CHECK (etat IN ('active', 'close')),
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL,
    clos_par_user_id UUID REFERENCES public.ent_user (id),
    clos_le TIMESTAMPTZ,
    motif_cloture TEXT CHECK (motif_cloture IS NULL OR length(btrim(motif_cloture)) BETWEEN 1 AND 300),
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_regie_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_regie_code_uq UNIQUE (etablissement_id, entite_id, code),
    CONSTRAINT ent_cg_regie_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_regie_plafonds_chk CHECK (plafond_depense_centimes <= plafond_avance_centimes),
    CONSTRAINT ent_cg_regie_cloture_chk CHECK ((etat = 'close') = (clos_le IS NOT NULL AND clos_par_user_id IS NOT NULL AND motif_cloture IS NOT NULL))
);
-- Un régisseur n'a qu'une régie active à la fois (séparation des fonctions, un seul fonds à justifier).
CREATE UNIQUE INDEX IF NOT EXISTS ent_cg_regie_regisseur_actif_uq ON public.ent_cg_regie (etablissement_id, regisseur_user_id) WHERE etat = 'active';

CREATE OR REPLACE FUNCTION public.ent_trg_cg_regie_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'régie d''avances : jamais supprimée (clôturée avec motif)';
    END IF;
    IF NEW.entite_id <> OLD.entite_id OR NEW.code <> OLD.code OR NEW.cree_par_user_id <> OLD.cree_par_user_id OR NEW.cree_le <> OLD.cree_le THEN
        RAISE EXCEPTION 'régie d''avances : entité, code et création ne changent pas';
    END IF;
    IF OLD.etat = 'close' THEN
        RAISE EXCEPTION 'régie d''avances : une régie clôturée ne change plus';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_regie_garde ON public.ent_cg_regie;
CREATE TRIGGER ent_cg_regie_garde BEFORE UPDATE OR DELETE ON public.ent_cg_regie
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_regie_garde();

-- Mouvements d'avance : consentie, reconstituée, restituée. Ajout seul, chacun avec son écriture validée.
CREATE TABLE IF NOT EXISTS public.ent_cg_regie_mouvement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    regie_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('avance_initiale', 'reconstitution', 'restitution')),
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0),
    date_mouvement DATE NOT NULL,
    reference TEXT CHECK (reference IS NULL OR length(btrim(reference)) BETWEEN 1 AND 80),
    ecriture_id UUID NOT NULL,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_cg_regie_mouvement_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_regie_mouvement_regie_fk FOREIGN KEY (etablissement_id, regie_id)
        REFERENCES public.ent_cg_regie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_regie_mouvement_ecriture_fk FOREIGN KEY (etablissement_id, ecriture_id)
        REFERENCES public.ent_cg_ecriture (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_cg_regie_mouvement_initiale_uq ON public.ent_cg_regie_mouvement (etablissement_id, regie_id) WHERE nature = 'avance_initiale';
CREATE INDEX IF NOT EXISTS ent_cg_regie_mouvement_regie_idx ON public.ent_cg_regie_mouvement (etablissement_id, regie_id, cree_le);
DROP TRIGGER IF EXISTS ent_cg_regie_mouvement_ajout_seul ON public.ent_cg_regie_mouvement;
CREATE TRIGGER ent_cg_regie_mouvement_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_regie_mouvement
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_ajout_seul();

-- Dépenses du régisseur.
CREATE TABLE IF NOT EXISTS public.ent_cg_regie_depense (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    regie_id UUID NOT NULL,
    numero TEXT NOT NULL CHECK (numero ~ '^RD-[0-9]{4}-[0-9]{5,}$'),
    date_depense DATE NOT NULL,
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 200),
    commercant TEXT CHECK (commercant IS NULL OR length(btrim(commercant)) BETWEEN 1 AND 120),
    etat TEXT NOT NULL DEFAULT 'a_justifier' CHECK (etat IN ('a_justifier', 'a_valider', 'validee', 'refusee', 'regularisee', 'annulee')),
    saisi_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL,
    echeance_justificatif TIMESTAMPTZ NOT NULL,
    -- Justificatif photographié : clé d'objet produite par le serveur, empreinte et type contrôlés (NJ-38).
    justificatif_cle_objet TEXT,
    justificatif_sha256 TEXT CHECK (justificatif_sha256 IS NULL OR justificatif_sha256 ~ '^[0-9a-f]{64}$'),
    justificatif_mime TEXT,
    justificatif_taille BIGINT CHECK (justificatif_taille IS NULL OR justificatif_taille > 0),
    justificatif_depose_le TIMESTAMPTZ,
    justificatif_depose_par_user_id UUID REFERENCES public.ent_user (id),
    -- Décision du comptable.
    compte_charge_numero TEXT CHECK (compte_charge_numero IS NULL OR compte_charge_numero ~ '^6[0-9]{5}$'),
    ecriture_id UUID,
    decide_par_user_id UUID REFERENCES public.ent_user (id),
    decide_le TIMESTAMPTZ,
    motif TEXT CHECK (motif IS NULL OR length(btrim(motif)) BETWEEN 1 AND 300),
    nb_relances SMALLINT NOT NULL DEFAULT 0 CHECK (nb_relances BETWEEN 0 AND 3),
    derniere_relance_le TIMESTAMPTZ,
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_regie_depense_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_regie_depense_numero_uq UNIQUE (etablissement_id, numero),
    CONSTRAINT ent_cg_regie_depense_regie_fk FOREIGN KEY (etablissement_id, regie_id)
        REFERENCES public.ent_cg_regie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_regie_depense_objet_fk FOREIGN KEY (etablissement_id, justificatif_cle_objet)
        REFERENCES public.ent_objet (etablissement_id, cle_objet) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_regie_depense_ecriture_fk FOREIGN KEY (etablissement_id, ecriture_id)
        REFERENCES public.ent_cg_ecriture (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_regie_depense_echeance_chk CHECK (echeance_justificatif > cree_le),
    CONSTRAINT ent_cg_regie_depense_justificatif_chk CHECK (
        (justificatif_cle_objet IS NULL) = (justificatif_sha256 IS NULL AND justificatif_mime IS NULL AND justificatif_taille IS NULL
            AND justificatif_depose_le IS NULL AND justificatif_depose_par_user_id IS NULL)
        AND (etat NOT IN ('a_valider', 'validee') OR justificatif_cle_objet IS NOT NULL)),
    CONSTRAINT ent_cg_regie_depense_validee_chk CHECK ((etat = 'validee') = (ecriture_id IS NOT NULL AND compte_charge_numero IS NOT NULL)),
    CONSTRAINT ent_cg_regie_depense_decision_chk CHECK (
        (etat NOT IN ('validee', 'refusee', 'regularisee', 'annulee')) OR (decide_par_user_id IS NOT NULL AND decide_le IS NOT NULL)),
    CONSTRAINT ent_cg_regie_depense_motif_chk CHECK (etat NOT IN ('refusee', 'regularisee', 'annulee') OR motif IS NOT NULL)
);
CREATE INDEX IF NOT EXISTS ent_cg_regie_depense_regie_idx ON public.ent_cg_regie_depense (etablissement_id, regie_id, etat, date_depense);
CREATE INDEX IF NOT EXISTS ent_cg_regie_depense_retard_idx ON public.ent_cg_regie_depense (etablissement_id, echeance_justificatif) WHERE etat = 'a_justifier';

CREATE OR REPLACE FUNCTION public.ent_trg_cg_regie_depense_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'dépense de régie : jamais supprimée (refusée ou annulée avec motif)';
    END IF;
    IF NEW.numero <> OLD.numero OR NEW.regie_id <> OLD.regie_id OR NEW.date_depense <> OLD.date_depense OR NEW.montant_centimes <> OLD.montant_centimes
       OR NEW.libelle <> OLD.libelle OR NEW.saisi_par_user_id <> OLD.saisi_par_user_id OR NEW.cree_le <> OLD.cree_le
       OR NEW.echeance_justificatif <> OLD.echeance_justificatif THEN
        RAISE EXCEPTION 'dépense de régie : numéro, date, montant, libellé, saisie et échéance ne changent pas';
    END IF;
    IF OLD.etat IN ('validee', 'regularisee', 'annulee') AND NEW.etat <> OLD.etat THEN
        RAISE EXCEPTION 'dépense de régie : état % définitif', OLD.etat;
    END IF;
    IF OLD.etat IN ('validee', 'regularisee', 'annulee') AND (NEW.justificatif_cle_objet IS DISTINCT FROM OLD.justificatif_cle_objet
       OR NEW.ecriture_id IS DISTINCT FROM OLD.ecriture_id OR NEW.compte_charge_numero IS DISTINCT FROM OLD.compte_charge_numero) THEN
        RAISE EXCEPTION 'dépense de régie : justificatif et écriture figés';
    END IF;
    IF NOT (NEW.etat = OLD.etat
         OR (OLD.etat = 'a_justifier' AND NEW.etat IN ('a_valider', 'refusee', 'annulee'))
         OR (OLD.etat = 'a_valider' AND NEW.etat IN ('validee', 'refusee', 'a_justifier', 'annulee'))
         OR (OLD.etat = 'refusee' AND NEW.etat IN ('a_valider', 'regularisee'))) THEN
        RAISE EXCEPTION 'dépense de régie : transition % vers % refusée', OLD.etat, NEW.etat;
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_regie_depense_garde ON public.ent_cg_regie_depense;
CREATE TRIGGER ent_cg_regie_depense_garde BEFORE UPDATE OR DELETE ON public.ent_cg_regie_depense
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_regie_depense_garde();

SELECT ent_rls_poser(ARRAY['ent_cg_regie', 'ent_cg_regie_mouvement', 'ent_cg_regie_depense']);

DO $$
DECLARE
    v_def TEXT;
    v_actions TEXT[];
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO v_def FROM pg_constraint c
     WHERE c.conrelid = 'public.ent_cg_geste'::regclass AND c.conname = 'ent_cg_geste_action_check';
    SELECT COALESCE(array_agg(DISTINCT m[1]), ARRAY[]::TEXT[]) INTO v_actions
      FROM regexp_matches(COALESCE(v_def, ''), '([a-z][a-z0-9]*_[a-z_0-9]+)', 'g') AS m;
    v_actions := v_actions || ARRAY['regie_creee', 'regie_regisseur_designe', 'regie_avance_consentie', 'regie_reconstituee', 'regie_restitution',
                                    'regie_cloturee', 'regie_depense_saisie', 'regie_justificatif_depose', 'regie_depense_validee',
                                    'regie_depense_refusee', 'regie_depense_regularisee', 'regie_depense_annulee', 'regie_relances'];
    ALTER TABLE public.ent_cg_geste DROP CONSTRAINT IF EXISTS ent_cg_geste_action_check;
    EXECUTE format('ALTER TABLE public.ent_cg_geste ADD CONSTRAINT ent_cg_geste_action_check CHECK (action = ANY (%L::text[]))',
                   (SELECT array_agg(DISTINCT a) FROM unnest(v_actions) AS a));
END
$$;
