-- 5510 — Socle 25 (paiements), lot P7 « remboursements et crédits » (`25_PAIEMENTS.md` ; CF-69). Aucun JSON, aucun CASCADE, RLS.
--
-- Un **crédit** est de l'argent que l'établissement doit au foyer payeur : trop-perçu d'un règlement, avoir non imputé, excédent
-- de bourse ou de voyage, caution, départ. Il naît **une fois** (une source = un crédit) et ne bouge ensuite que par des
-- **mouvements ajoutés** : imputation sur une pièce du **même foyer**, ou remboursement (réservé dès la demande, rendu si la demande
-- est annulée). La somme des mouvements ne dépasse jamais le crédit. Le remboursement par virement ne part que vers l'IBAN d'un
-- **mandat actif du même foyer** (IBAN vérifié par P2) : jamais d'IBAN dans ces tables. N3 puis **seconde validation par une autre
-- personne** au-delà du seuil ; « remis » seulement par un geste de remise ; « exécuté » constaté (relevé, ou à la main avec mention).

CREATE TABLE IF NOT EXISTS public.ent_pay_credit (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    numero BIGINT NOT NULL CHECK (numero >= 1),
    foyer_id UUID NOT NULL REFERENCES public.ent_foyer (id),
    origine TEXT NOT NULL CHECK (origine IN ('trop_percu', 'trop_percu_prelevement', 'avoir', 'excedent_bourse', 'excedent_voyage', 'caution', 'depart')),
    source_reglement_id UUID REFERENCES public.ent_fin_reglement (id),
    source_avoir_id UUID REFERENCES public.ent_fac_facture (id),
    -- Prélèvement exécuté alors que la pièce avait été réglée entre-temps : la part en trop est due au foyer.
    source_prelevement_id UUID REFERENCES public.ent_fac_sepa_prelevement (id),
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0 AND montant_centimes <= 100000000),
    motif TEXT CHECK (motif IS NULL OR length(btrim(motif)) BETWEEN 1 AND 300),
    cree_par UUID REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    dormant_depuis DATE,
    CONSTRAINT ent_pay_credit_numero_uq UNIQUE (etablissement_id, numero),
    CONSTRAINT ent_pay_credit_source_chk CHECK (
        (origine = 'trop_percu' AND source_reglement_id IS NOT NULL AND source_avoir_id IS NULL AND source_prelevement_id IS NULL)
        OR (origine = 'trop_percu_prelevement' AND source_prelevement_id IS NOT NULL AND source_reglement_id IS NULL AND source_avoir_id IS NULL)
        OR (origine = 'avoir' AND source_avoir_id IS NOT NULL AND source_reglement_id IS NULL AND source_prelevement_id IS NULL)
        OR (origine NOT IN ('trop_percu', 'trop_percu_prelevement', 'avoir') AND source_reglement_id IS NULL AND source_avoir_id IS NULL
            AND source_prelevement_id IS NULL AND motif IS NOT NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_pay_credit_reglement_uq ON public.ent_pay_credit (source_reglement_id) WHERE source_reglement_id IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS ent_pay_credit_avoir_uq ON public.ent_pay_credit (source_avoir_id) WHERE source_avoir_id IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS ent_pay_credit_prelevement_uq ON public.ent_pay_credit (source_prelevement_id) WHERE source_prelevement_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS ent_pay_credit_foyer_idx ON public.ent_pay_credit (etablissement_id, foyer_id, cree_le DESC);

CREATE TABLE IF NOT EXISTS public.ent_pay_remboursement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    numero BIGINT NOT NULL CHECK (numero >= 1),
    credit_id UUID NOT NULL REFERENCES public.ent_pay_credit (id),
    foyer_id UUID NOT NULL REFERENCES public.ent_foyer (id),
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0),
    mode TEXT NOT NULL CHECK (mode IN ('virement', 'cheque')),
    mandat_id UUID REFERENCES public.ent_fac_sepa_mandat (id),
    statut TEXT NOT NULL DEFAULT 'a_valider' CHECK (statut IN ('a_valider', 'attente_seconde_validation', 'valide', 'remis', 'execute', 'annule')),
    seuil_seconde_validation_centimes BIGINT NOT NULL CHECK (seuil_seconde_validation_centimes >= 0),
    demande_par UUID NOT NULL REFERENCES public.ent_user (id),
    demande_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    valide_1_par UUID REFERENCES public.ent_user (id),
    valide_1_le TIMESTAMPTZ,
    valide_2_par UUID REFERENCES public.ent_user (id),
    valide_2_le TIMESTAMPTZ,
    remis_par UUID REFERENCES public.ent_user (id),
    remis_le TIMESTAMPTZ,
    reference_remise TEXT CHECK (reference_remise IS NULL OR length(btrim(reference_remise)) BETWEEN 1 AND 120),
    execute_le DATE,
    execute_mention TEXT CHECK (execute_mention IS NULL OR length(execute_mention) <= 200),
    annule_par UUID REFERENCES public.ent_user (id),
    annule_le TIMESTAMPTZ,
    motif_annulation TEXT CHECK (motif_annulation IS NULL OR length(btrim(motif_annulation)) BETWEEN 1 AND 300),
    CONSTRAINT ent_pay_remboursement_numero_uq UNIQUE (etablissement_id, numero),
    CONSTRAINT ent_pay_remboursement_mandat_chk CHECK ((mode = 'virement') = (mandat_id IS NOT NULL)),
    CONSTRAINT ent_pay_remboursement_deux_personnes_chk CHECK (valide_2_par IS NULL OR valide_2_par <> valide_1_par),
    CONSTRAINT ent_pay_remboursement_annule_chk CHECK ((statut = 'annule') = (annule_par IS NOT NULL AND motif_annulation IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS ent_pay_remboursement_credit_idx ON public.ent_pay_remboursement (etablissement_id, credit_id);

CREATE TABLE IF NOT EXISTS public.ent_pay_credit_mouvement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    credit_id UUID NOT NULL REFERENCES public.ent_pay_credit (id),
    type TEXT NOT NULL CHECK (type IN ('imputation', 'remboursement', 'restitution', 'reprise')),
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0),
    facture_id UUID REFERENCES public.ent_fac_facture (id),
    encaissement_id UUID REFERENCES public.ent_fac_encaissement (id),
    remboursement_id UUID REFERENCES public.ent_pay_remboursement (id),
    cree_par UUID REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_pay_credit_mouvement_lien_chk CHECK (
        (type = 'imputation' AND facture_id IS NOT NULL AND remboursement_id IS NULL)
        OR (type = 'reprise' AND facture_id IS NOT NULL AND encaissement_id IS NOT NULL AND remboursement_id IS NULL)
        OR (type IN ('remboursement', 'restitution') AND remboursement_id IS NOT NULL AND facture_id IS NULL))
);
CREATE INDEX IF NOT EXISTS ent_pay_credit_mouvement_credit_idx ON public.ent_pay_credit_mouvement (etablissement_id, credit_id);

-- **Reprise** : un chèque revient impayé alors que le crédit qu'il avait fait naître est déjà sorti (imputé ou remboursé). La banque a
-- tranché : l'impayé s'enregistre toujours, et ce qui est sorti redevient dû par le foyer, sous la forme d'un encaissement
-- **négatif** porté par la pièce et désignant le crédit repris (ni frais, ni nouvelle facture).
ALTER TABLE public.ent_fac_encaissement ADD COLUMN IF NOT EXISTS reprise_credit_id UUID REFERENCES public.ent_pay_credit (id);
ALTER TABLE public.ent_fac_encaissement DROP CONSTRAINT IF EXISTS ent_fac_encaissement_montant_chk;
ALTER TABLE public.ent_fac_encaissement ADD CONSTRAINT ent_fac_encaissement_montant_chk CHECK (
    (montant_centimes > 0 AND contrepasse_encaissement_id IS NULL AND contre_passe_id IS NULL AND reprise_credit_id IS NULL)
    OR (montant_centimes < 0 AND reprise_credit_id IS NULL AND (contrepasse_encaissement_id IS NOT NULL OR contre_passe_id IS NOT NULL))
    OR (montant_centimes < 0 AND reprise_credit_id IS NOT NULL AND contrepasse_encaissement_id IS NULL AND contre_passe_id IS NULL));

-- Ce qui est sorti d'un crédit = imputations + remboursements − restitutions − reprises.
CREATE OR REPLACE FUNCTION public.ent_pay_credit_sorties(p_etab UUID, p_credit UUID) RETURNS BIGINT
LANGUAGE sql STABLE
SET search_path = pg_catalog, public, pg_temp
AS $$
    SELECT COALESCE(sum(CASE WHEN m.type IN ('restitution', 'reprise') THEN -m.montant_centimes ELSE m.montant_centimes END), 0)::BIGINT
      FROM public.ent_pay_credit_mouvement m WHERE m.etablissement_id = p_etab AND m.credit_id = p_credit;
$$;

-- Trop encaissé d'une pièce = encaissements + avoirs imputés − total (négatif : il reste à payer).
CREATE OR REPLACE FUNCTION public.ent_fac_facture_surplus(p_etab UUID, p_facture UUID) RETURNS BIGINT
LANGUAGE sql STABLE
SET search_path = pg_catalog, public, pg_temp
AS $$
    SELECT (COALESCE((SELECT sum(e.montant_centimes) FROM public.ent_fac_encaissement e
                       WHERE e.etablissement_id = f.etablissement_id AND e.facture_id = f.id), 0)
          + COALESCE((SELECT sum(x.montant_centimes) FROM public.ent_fin_lettrage x
                       WHERE x.etablissement_id = f.etablissement_id AND x.facture_id = f.id AND x.piece = 'avoir'), 0)
          - f.total_centimes)::BIGINT
      FROM public.ent_fac_facture f WHERE f.etablissement_id = p_etab AND f.id = p_facture;
$$;

-- Reste d'un crédit = montant − sorties. Zéro si l'argent n'est finalement pas entré : règlement d'origine annulé (erreur de saisie,
-- chèque impayé) ou prélèvement d'origine rejeté. Un crédit de **prélèvement en trop** ne dépasse en outre jamais le trop encaissé
-- **actuel** de sa pièce : si le chèque qui faisait double emploi est annulé, le prélèvement ne fait plus que payer la pièce. Plusieurs
-- crédits de la même pièce se partagent ce trop encaissé, le plus récent d'abord.
CREATE OR REPLACE FUNCTION public.ent_pay_credit_reste(p_etab UUID, p_credit UUID) RETURNS BIGINT
LANGUAGE sql STABLE
SET search_path = pg_catalog, public, pg_temp
AS $$
    SELECT CASE WHEN EXISTS (SELECT 1 FROM public.ent_fin_reglement_annulation a
                              WHERE a.etablissement_id = c.etablissement_id AND a.reglement_id = c.source_reglement_id)
                  OR EXISTS (SELECT 1 FROM public.ent_fac_sepa_prelevement p
                              WHERE p.etablissement_id = c.etablissement_id AND p.id = c.source_prelevement_id AND p.statut = 'rejete')
                THEN 0
                WHEN c.source_prelevement_id IS NULL THEN c.montant_centimes - public.ent_pay_credit_sorties(c.etablissement_id, c.id)
                ELSE GREATEST(0, LEAST(
                       c.montant_centimes - public.ent_pay_credit_sorties(c.etablissement_id, c.id),
                       (SELECT public.ent_fac_facture_surplus(c.etablissement_id, p.facture_id)
                               - COALESCE((SELECT sum(public.ent_pay_credit_sorties(k.etablissement_id, k.id)
                                                      + CASE WHEN q.statut <> 'rejete' AND (k.cree_le, k.id) > (c.cree_le, c.id)
                                                             THEN k.montant_centimes - public.ent_pay_credit_sorties(k.etablissement_id, k.id)
                                                             ELSE 0 END)
                                             FROM public.ent_pay_credit k
                                             JOIN public.ent_fac_sepa_prelevement q ON q.etablissement_id = k.etablissement_id AND q.id = k.source_prelevement_id
                                            WHERE k.etablissement_id = c.etablissement_id AND q.facture_id = p.facture_id), 0)
                          FROM public.ent_fac_sepa_prelevement p
                         WHERE p.etablissement_id = c.etablissement_id AND p.id = c.source_prelevement_id)))::BIGINT
           END
      FROM public.ent_pay_credit c WHERE c.etablissement_id = p_etab AND c.id = p_credit;
$$;

CREATE OR REPLACE FUNCTION public.ent_pay_credit_mouvement_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE v_foyer UUID; v_etab UUID; v_f_foyer UUID; v_f_etab UUID; v_reste BIGINT;
BEGIN
    IF TG_OP <> 'INSERT' THEN
        RAISE EXCEPTION 'ent_pay_credit_mouvement : ajout seul' USING ERRCODE = '23514';
    END IF;
    SELECT foyer_id, etablissement_id INTO v_foyer, v_etab
      FROM public.ent_pay_credit WHERE id = NEW.credit_id FOR UPDATE;
    IF NOT FOUND OR v_etab <> NEW.etablissement_id THEN
        RAISE EXCEPTION 'ent_pay_credit_mouvement : crédit inconnu' USING ERRCODE = '23514';
    END IF;
    IF NEW.type IN ('imputation', 'reprise') THEN
        SELECT foyer_id, etablissement_id INTO v_f_foyer, v_f_etab FROM public.ent_fac_facture WHERE id = NEW.facture_id;
        IF NOT FOUND OR v_f_etab <> NEW.etablissement_id OR v_f_foyer <> v_foyer THEN
            RAISE EXCEPTION 'ent_pay_credit_mouvement : un crédit ne s''impute et ne se reprend que sur une pièce du même foyer payeur' USING ERRCODE = '23514';
        END IF;
    END IF;
    v_reste := public.ent_pay_credit_reste(NEW.etablissement_id, NEW.credit_id);
    IF NEW.type IN ('restitution', 'reprise') THEN
        IF NEW.montant_centimes > public.ent_pay_credit_sorties(NEW.etablissement_id, NEW.credit_id) THEN
            RAISE EXCEPTION 'ent_pay_credit_mouvement : restitution ou reprise supérieure à ce qui a été sorti' USING ERRCODE = '23514';
        END IF;
    ELSIF NEW.montant_centimes > v_reste THEN
        RAISE EXCEPTION 'ent_pay_credit_mouvement : le mouvement dépasse le reste du crédit' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_pay_credit_mouvement_garde_trg ON public.ent_pay_credit_mouvement;
CREATE TRIGGER ent_pay_credit_mouvement_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_pay_credit_mouvement
    FOR EACH ROW EXECUTE FUNCTION public.ent_pay_credit_mouvement_garde();

CREATE OR REPLACE FUNCTION public.ent_pay_credit_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_pay_credit : suppression interdite' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'INSERT' THEN
        -- Aucun crédit ne naît d'un règlement annulé : l'argent n'est pas entré.
        IF NEW.source_reglement_id IS NOT NULL AND EXISTS (SELECT 1 FROM public.ent_fin_reglement_annulation a
               WHERE a.etablissement_id = NEW.etablissement_id AND a.reglement_id = NEW.source_reglement_id) THEN
            RAISE EXCEPTION 'ent_pay_credit : le règlement d''origine est annulé' USING ERRCODE = '23514';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.id <> OLD.id OR NEW.etablissement_id <> OLD.etablissement_id OR NEW.numero <> OLD.numero OR NEW.foyer_id <> OLD.foyer_id
       OR NEW.origine <> OLD.origine OR NEW.montant_centimes <> OLD.montant_centimes
       OR NEW.source_reglement_id IS DISTINCT FROM OLD.source_reglement_id OR NEW.source_avoir_id IS DISTINCT FROM OLD.source_avoir_id
       OR NEW.source_prelevement_id IS DISTINCT FROM OLD.source_prelevement_id THEN
        RAISE EXCEPTION 'ent_pay_credit : seule la dormance évolue' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_pay_credit_ajout_seul_trg ON public.ent_pay_credit;
CREATE TRIGGER ent_pay_credit_ajout_seul_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_pay_credit
    FOR EACH ROW EXECUTE FUNCTION public.ent_pay_credit_ajout_seul();

CREATE OR REPLACE FUNCTION public.ent_pay_remboursement_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE v_foyer UUID; v_statut TEXT;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_pay_remboursement : suppression interdite' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'INSERT' THEN
        SELECT foyer_id INTO v_foyer FROM public.ent_pay_credit WHERE id = NEW.credit_id;
        IF NOT FOUND OR v_foyer <> NEW.foyer_id THEN
            RAISE EXCEPTION 'ent_pay_remboursement : le foyer est celui du crédit' USING ERRCODE = '23514';
        END IF;
        IF NEW.mandat_id IS NOT NULL THEN
            SELECT statut INTO v_statut FROM public.ent_fac_sepa_mandat WHERE id = NEW.mandat_id AND foyer_id = NEW.foyer_id AND etablissement_id = NEW.etablissement_id;
            IF NOT FOUND OR v_statut <> 'actif' THEN
                RAISE EXCEPTION 'ent_pay_remboursement : le virement part vers l''IBAN d''un mandat actif du même foyer' USING ERRCODE = '23514';
            END IF;
        END IF;
        RETURN NEW;
    END IF;
    IF OLD.statut IN ('execute', 'annule') THEN
        RAISE EXCEPTION 'ent_pay_remboursement : un remboursement % ne change plus', OLD.statut USING ERRCODE = '23514';
    END IF;
    IF NEW.id <> OLD.id OR NEW.etablissement_id <> OLD.etablissement_id OR NEW.numero <> OLD.numero OR NEW.credit_id <> OLD.credit_id
       OR NEW.foyer_id <> OLD.foyer_id OR NEW.montant_centimes <> OLD.montant_centimes OR NEW.mode <> OLD.mode
       OR NEW.mandat_id IS DISTINCT FROM OLD.mandat_id OR NEW.demande_par <> OLD.demande_par
       OR NEW.seuil_seconde_validation_centimes <> OLD.seuil_seconde_validation_centimes THEN
        RAISE EXCEPTION 'ent_pay_remboursement : seules les validations, la remise et l''exécution évoluent' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_pay_remboursement_garde_trg ON public.ent_pay_remboursement;
CREATE TRIGGER ent_pay_remboursement_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_pay_remboursement
    FOR EACH ROW EXECUTE FUNCTION public.ent_pay_remboursement_garde();

SELECT public.ent_rls_poser(ARRAY['ent_pay_credit', 'ent_pay_credit_mouvement', 'ent_pay_remboursement']);
