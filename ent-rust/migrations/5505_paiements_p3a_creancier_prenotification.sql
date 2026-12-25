-- 5505 — Socle 25 (paiements), lot P3a « créancier versionné, pré-notification prouvée » (`25_PAIEMENTS.md` §7.3 ; R-P2, R-P6 ;
-- S-172). Aucun JSON, aucun CASCADE, RLS.
--
-- * `ent_pay_creancier` : identité du créancier SEPA (nom, ICS, IBAN chiffré, BIC chiffré, adresse structurée), une ligne par
--   version. Changement = proposition + second validateur (autre personne) + alerte aux comptables + délai de 24 h avant le
--   premier lot sur un nouveau compte (`utilisable_des`). Une série de pièces a un créancier actif au plus.
-- * `ent_pay_prenotification` (+ `_echeance`) : l'échéancier annoncé au payeur. « Remise prouvée » = in-app **et** e-mail, ou
--   courrier. Les échéances annoncées ne se modifient jamais (ajout seul) : un changement de montant ou de date = une
--   pré-notification spécifique qui remplace la précédente.
-- * `ent_pay_echeance_prenotifiee` : la règle R-P6, **en base** : aucun prélèvement de lot sans pré-notification prouvée,
--   assez tôt, au bon jour et pour un montant au plus égal à ce qui a été annoncé.

ALTER TABLE public.ent_fin_parametres
    ADD COLUMN IF NOT EXISTS lot_seuil_seconde_validation_centimes BIGINT NOT NULL DEFAULT 5000000,
    ADD COLUMN IF NOT EXISTS prelevement_frst_actif BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE public.ent_fin_parametres DROP CONSTRAINT IF EXISTS ent_fin_parametres_lot_seuil_chk;
ALTER TABLE public.ent_fin_parametres ADD CONSTRAINT ent_fin_parametres_lot_seuil_chk CHECK (
    lot_seuil_seconde_validation_centimes BETWEEN 0 AND 100000000000);

-- ── Créancier ───────────────────────────────────────────────────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_pay_creancier (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    serie TEXT NOT NULL DEFAULT 'principale' CHECK (length(serie) BETWEEN 1 AND 40),
    version INTEGER NOT NULL CHECK (version >= 1),
    nom TEXT NOT NULL CHECK (length(nom) BETWEEN 1 AND 140),
    ics TEXT NOT NULL CHECK (length(ics) BETWEEN 1 AND 35),
    iban TEXT NOT NULL,
    bic TEXT,
    iban_empreinte TEXT NOT NULL,
    adresse_rue TEXT NOT NULL CHECK (length(adresse_rue) BETWEEN 1 AND 70),
    adresse_numero TEXT CHECK (adresse_numero IS NULL OR length(adresse_numero) <= 16),
    adresse_code_postal TEXT NOT NULL CHECK (length(adresse_code_postal) BETWEEN 1 AND 16),
    adresse_ville TEXT NOT NULL CHECK (length(adresse_ville) BETWEEN 1 AND 35),
    adresse_pays TEXT NOT NULL DEFAULT 'FR' CHECK (adresse_pays ~ '^[A-Z]{2}$'),
    etat TEXT NOT NULL DEFAULT 'en_attente_second' CHECK (etat IN ('en_attente_second', 'actif', 'remplace', 'refuse')),
    propose_par UUID NOT NULL,
    propose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    valide_par UUID,
    valide_le TIMESTAMPTZ,
    motif TEXT CHECK (motif IS NULL OR length(motif) <= 300),
    actif_le TIMESTAMPTZ,
    -- Premier instant où un lot peut utiliser ce créancier (activation + 24 h si le compte change).
    utilisable_des TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_pay_creancier_uq UNIQUE (etablissement_id, serie, version),
    CONSTRAINT ent_pay_creancier_id_uq UNIQUE (etablissement_id, id),
    -- Le second validateur n'est jamais celui qui propose.
    CONSTRAINT ent_pay_creancier_second_chk CHECK (valide_par IS NULL OR valide_par <> propose_par),
    CONSTRAINT ent_pay_creancier_actif_chk CHECK (etat <> 'actif' OR (valide_par IS NOT NULL AND utilisable_des IS NOT NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_pay_creancier_actif_uq ON public.ent_pay_creancier (etablissement_id, serie) WHERE etat = 'actif';
CREATE UNIQUE INDEX IF NOT EXISTS ent_pay_creancier_attente_uq ON public.ent_pay_creancier (etablissement_id, serie) WHERE etat = 'en_attente_second';

CREATE OR REPLACE FUNCTION public.ent_pay_creancier_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_pay_creancier : suppression interdite (historique du créancier)' USING ERRCODE = '23514';
    END IF;
    IF NEW.nom IS DISTINCT FROM OLD.nom OR NEW.ics IS DISTINCT FROM OLD.ics OR NEW.iban IS DISTINCT FROM OLD.iban
       OR NEW.bic IS DISTINCT FROM OLD.bic OR NEW.iban_empreinte IS DISTINCT FROM OLD.iban_empreinte
       OR NEW.serie <> OLD.serie OR NEW.version <> OLD.version OR NEW.propose_par <> OLD.propose_par
       OR NEW.adresse_rue IS DISTINCT FROM OLD.adresse_rue OR NEW.adresse_code_postal IS DISTINCT FROM OLD.adresse_code_postal
       OR NEW.adresse_ville IS DISTINCT FROM OLD.adresse_ville OR NEW.adresse_pays IS DISTINCT FROM OLD.adresse_pays
       OR NEW.adresse_numero IS DISTINCT FROM OLD.adresse_numero THEN
        RAISE EXCEPTION 'ent_pay_creancier : une version ne se modifie pas (changement = nouvelle version)' USING ERRCODE = '23514';
    END IF;
    IF OLD.etat IN ('remplace', 'refuse') AND NEW.etat <> OLD.etat THEN
        RAISE EXCEPTION 'ent_pay_creancier : une version % ne change plus d''état', OLD.etat USING ERRCODE = '23514';
    END IF;
    IF NEW.etat = 'actif' AND OLD.etat <> 'actif' AND OLD.etat <> 'en_attente_second' THEN
        RAISE EXCEPTION 'ent_pay_creancier : activation depuis % refusée', OLD.etat USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_pay_creancier_garde_trg ON public.ent_pay_creancier;
CREATE TRIGGER ent_pay_creancier_garde_trg BEFORE UPDATE OR DELETE ON public.ent_pay_creancier
    FOR EACH ROW EXECUTE FUNCTION public.ent_pay_creancier_garde();

-- ── Pré-notification ────────────────────────────────────────────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_pay_prenotification (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    foyer_id UUID NOT NULL,
    mandat_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('annuelle', 'specifique')),
    -- Délai annoncé (jours calendaires) au moment de la remise : paramètre S-172, jamais moins de 2.
    delai_jours SMALLINT NOT NULL CHECK (delai_jours BETWEEN 2 AND 60),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    remise_in_app_le TIMESTAMPTZ,
    remise_email_le TIMESTAMPTZ,
    remise_courrier_le TIMESTAMPTZ,
    courrier_reference TEXT CHECK (courrier_reference IS NULL OR length(courrier_reference) <= 120),
    -- Posé quand la preuve est complète (in-app ET e-mail, ou courrier) ; instant de la remise, point de départ du délai.
    remise_prouvee_le TIMESTAMPTZ,
    annulee_le TIMESTAMPTZ,
    annulee_motif TEXT CHECK (annulee_motif IS NULL OR length(annulee_motif) <= 300),
    CONSTRAINT ent_pay_prenotification_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_pay_prenotification_mandat_fk FOREIGN KEY (etablissement_id, mandat_id)
        REFERENCES public.ent_fac_sepa_mandat (etablissement_id, id),
    CONSTRAINT ent_pay_prenotification_preuve_chk CHECK (
        remise_prouvee_le IS NULL
        OR (remise_in_app_le IS NOT NULL AND remise_email_le IS NOT NULL)
        OR remise_courrier_le IS NOT NULL)
);
CREATE INDEX IF NOT EXISTS ent_pay_prenotification_foyer_idx ON public.ent_pay_prenotification (etablissement_id, foyer_id, cree_le DESC);

CREATE TABLE IF NOT EXISTS public.ent_pay_prenotification_echeance (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    prenotification_id UUID NOT NULL,
    echeance_id UUID NOT NULL,
    facture_id UUID NOT NULL,
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0),
    date_prevue DATE NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_pay_prenotification_echeance_fk FOREIGN KEY (etablissement_id, prenotification_id)
        REFERENCES public.ent_pay_prenotification (etablissement_id, id),
    CONSTRAINT ent_pay_prenotification_echeance_uq UNIQUE (etablissement_id, prenotification_id, echeance_id)
);
CREATE INDEX IF NOT EXISTS ent_pay_prenotification_echeance_ech_idx ON public.ent_pay_prenotification_echeance (etablissement_id, echeance_id);

-- Échéances annoncées : ajout seul.
CREATE OR REPLACE FUNCTION public.ent_pay_prenotification_echeance_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION 'ent_pay_prenotification_echeance : ajout seul (l''annonce faite au payeur ne se modifie pas)' USING ERRCODE = '23514';
END;
$$;
DROP TRIGGER IF EXISTS ent_pay_prenotification_echeance_ajout_seul_trg ON public.ent_pay_prenotification_echeance;
CREATE TRIGGER ent_pay_prenotification_echeance_ajout_seul_trg BEFORE UPDATE OR DELETE ON public.ent_pay_prenotification_echeance
    FOR EACH ROW EXECUTE FUNCTION public.ent_pay_prenotification_echeance_ajout_seul();

-- Seules la remise (preuves) et l'annulation évoluent ; la preuve, une fois posée, ne s'efface pas.
CREATE OR REPLACE FUNCTION public.ent_pay_prenotification_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_pay_prenotification : suppression interdite' USING ERRCODE = '23514';
    END IF;
    IF NEW.foyer_id <> OLD.foyer_id OR NEW.mandat_id <> OLD.mandat_id OR NEW.nature <> OLD.nature
       OR NEW.delai_jours <> OLD.delai_jours OR NEW.cree_par <> OLD.cree_par OR NEW.cree_le <> OLD.cree_le THEN
        RAISE EXCEPTION 'ent_pay_prenotification : seules la remise et l''annulation évoluent' USING ERRCODE = '23514';
    END IF;
    IF (OLD.remise_in_app_le IS NOT NULL AND NEW.remise_in_app_le IS DISTINCT FROM OLD.remise_in_app_le)
       OR (OLD.remise_email_le IS NOT NULL AND NEW.remise_email_le IS DISTINCT FROM OLD.remise_email_le)
       OR (OLD.remise_courrier_le IS NOT NULL AND NEW.remise_courrier_le IS DISTINCT FROM OLD.remise_courrier_le)
       OR (OLD.remise_prouvee_le IS NOT NULL AND NEW.remise_prouvee_le IS DISTINCT FROM OLD.remise_prouvee_le) THEN
        RAISE EXCEPTION 'ent_pay_prenotification : une preuve de remise ne se modifie pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.annulee_le IS NOT NULL AND NEW.annulee_le IS DISTINCT FROM OLD.annulee_le THEN
        RAISE EXCEPTION 'ent_pay_prenotification : annulation définitive' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_pay_prenotification_garde_trg ON public.ent_pay_prenotification;
CREATE TRIGGER ent_pay_prenotification_garde_trg BEFORE UPDATE OR DELETE ON public.ent_pay_prenotification
    FOR EACH ROW EXECUTE FUNCTION public.ent_pay_prenotification_garde();

-- R-P6 en base. Renvoie la pré-notification qui couvre le prélèvement de cette échéance à cette date, ou NULL.
-- La pré-notification qui compte est la **dernière** non annulée portant l'échéance (une spécifique remplace l'annuelle) ;
-- elle doit être prouvée, annoncer ce jour-là, un montant au moins égal, et avoir été remise `delai_jours` avant ce jour.
CREATE OR REPLACE FUNCTION public.ent_pay_echeance_prenotifiee(p_etab UUID, p_echeance UUID, p_date DATE, p_montant BIGINT)
RETURNS UUID
LANGUAGE sql STABLE
SET search_path = pg_catalog, public, pg_temp
AS $$
    SELECT d.id FROM (
        SELECT p.id, p.remise_prouvee_le, p.delai_jours, l.date_prevue, l.montant_centimes
          FROM public.ent_pay_prenotification_echeance l
          JOIN public.ent_pay_prenotification p ON p.etablissement_id = l.etablissement_id AND p.id = l.prenotification_id
         WHERE l.etablissement_id = p_etab AND l.echeance_id = p_echeance AND p.annulee_le IS NULL
         ORDER BY p.cree_le DESC, p.id DESC LIMIT 1) d
     WHERE d.remise_prouvee_le IS NOT NULL
       AND d.date_prevue = p_date
       AND d.montant_centimes >= p_montant
       AND (d.remise_prouvee_le AT TIME ZONE 'Europe/Paris')::date <= p_date - d.delai_jours::int;
$$;

SELECT public.ent_rls_poser(ARRAY['ent_pay_creancier', 'ent_pay_prenotification', 'ent_pay_prenotification_echeance']);
