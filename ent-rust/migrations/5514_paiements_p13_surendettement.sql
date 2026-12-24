-- 5514 — Socle 25 (paiements), lot P13 « surendettement » (`25_PAIEMENTS.md` PAY-213 à PAY-215, R-P25 ; C. consom. L. 722-2 et L. 722-5).
-- Aucun JSON, aucun CASCADE, RLS.
--
-- Une **procédure de surendettement** est déclarée par la comptabilité pour un foyer, à la date de recevabilité. Dès cette date :
-- aucune relance (fonction `ent_pay_relances_suspendues`), aucun prélèvement d'une échéance **antérieure** à la recevabilité
-- (le débiteur n'a pas le droit de la payer : le lot l'écarte avec son explication), échéances postérieures maintenues. L'**état de
-- créance** est figé à la déclaration (montant et nombre de pièces). La décision de la commission (plan, mesures imposées,
-- effacement, rétablissement) est posée une fois, par une personne habilitée, avec son motif ; l'effacement enregistre la perte
-- (sans reprise). Ajout puis une seule décision (ou le passage plan/mesures → effacement ou rétablissement) ; rien ne se supprime.

CREATE TABLE IF NOT EXISTS public.ent_pay_surendettement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    numero BIGINT NOT NULL CHECK (numero >= 1),
    foyer_id UUID NOT NULL REFERENCES public.ent_foyer (id),
    commission TEXT NOT NULL CHECK (length(btrim(commission)) BETWEEN 1 AND 120),
    date_recevabilite DATE NOT NULL,
    date_bodacc DATE,
    statut TEXT NOT NULL DEFAULT 'ouvert' CHECK (statut IN ('ouvert', 'plan', 'mesures', 'efface', 'retabli')),
    creance_centimes BIGINT NOT NULL CHECK (creance_centimes >= 0),
    nb_pieces INTEGER NOT NULL CHECK (nb_pieces >= 0),
    ouvert_par UUID NOT NULL REFERENCES public.ent_user (id),
    ouvert_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    decision_par UUID REFERENCES public.ent_user (id),
    decision_le TIMESTAMPTZ,
    decision_motif TEXT CHECK (decision_motif IS NULL OR length(btrim(decision_motif)) BETWEEN 1 AND 300),
    perte_centimes BIGINT CHECK (perte_centimes IS NULL OR perte_centimes >= 0),
    CONSTRAINT ent_pay_surendettement_numero_uq UNIQUE (etablissement_id, numero),
    CONSTRAINT ent_pay_surendettement_decision_chk CHECK (
        (statut = 'ouvert' AND decision_par IS NULL AND decision_le IS NULL AND decision_motif IS NULL AND perte_centimes IS NULL)
        OR (statut <> 'ouvert' AND decision_par IS NOT NULL AND decision_le IS NOT NULL AND decision_motif IS NOT NULL)),
    CONSTRAINT ent_pay_surendettement_perte_chk CHECK ((statut = 'efface') = (perte_centimes IS NOT NULL))
);
-- Une seule procédure en cours par foyer.
CREATE UNIQUE INDEX IF NOT EXISTS ent_pay_surendettement_en_cours_uq
    ON public.ent_pay_surendettement (etablissement_id, foyer_id) WHERE statut IN ('ouvert', 'plan', 'mesures');
CREATE INDEX IF NOT EXISTS ent_pay_surendettement_foyer_idx ON public.ent_pay_surendettement (etablissement_id, foyer_id, date_recevabilite);

CREATE OR REPLACE FUNCTION public.ent_pay_surendettement_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_pay_surendettement : suppression interdite' USING ERRCODE = '23514';
    END IF;
    IF OLD.statut IN ('efface', 'retabli') THEN
        RAISE EXCEPTION 'ent_pay_surendettement : une procédure terminée ne change plus' USING ERRCODE = '23514';
    END IF;
    IF NEW.id <> OLD.id OR NEW.etablissement_id <> OLD.etablissement_id OR NEW.numero <> OLD.numero OR NEW.foyer_id <> OLD.foyer_id
       OR NEW.commission <> OLD.commission OR NEW.date_recevabilite <> OLD.date_recevabilite
       OR NEW.creance_centimes <> OLD.creance_centimes OR NEW.nb_pieces <> OLD.nb_pieces
       OR NEW.ouvert_par <> OLD.ouvert_par OR NEW.ouvert_le <> OLD.ouvert_le THEN
        RAISE EXCEPTION 'ent_pay_surendettement : seules la date de BODACC et la décision évoluent' USING ERRCODE = '23514';
    END IF;
    IF OLD.date_bodacc IS NOT NULL AND NEW.date_bodacc IS DISTINCT FROM OLD.date_bodacc THEN
        RAISE EXCEPTION 'ent_pay_surendettement : la date de BODACC se pose une fois' USING ERRCODE = '23514';
    END IF;
    IF OLD.statut IN ('plan', 'mesures') AND NEW.statut NOT IN ('efface', 'retabli', OLD.statut) THEN
        RAISE EXCEPTION 'ent_pay_surendettement : transition de décision interdite' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_pay_surendettement_garde_trg ON public.ent_pay_surendettement;
CREATE TRIGGER ent_pay_surendettement_garde_trg BEFORE UPDATE OR DELETE ON public.ent_pay_surendettement
    FOR EACH ROW EXECUTE FUNCTION public.ent_pay_surendettement_garde();

-- ── Relances suspendues : + procédure de surendettement en cours (R-P25) ───────────────────────────────────────────
CREATE OR REPLACE FUNCTION public.ent_pay_relances_suspendues(p_etab UUID, p_foyer UUID, p_jour DATE) RETURNS boolean
LANGUAGE sql STABLE
SET search_path = pg_catalog, public, pg_temp
AS $$
    SELECT EXISTS (SELECT 1 FROM public.ent_pay_rtransaction r
                    WHERE r.etablissement_id = p_etab AND r.foyer_id = p_foyer AND r.type = 'refund'
                      AND r.pause_relances_jusqu IS NOT NULL AND r.pause_relances_jusqu >= p_jour)
        OR EXISTS (SELECT 1 FROM public.ent_pay_situation s
                    WHERE s.etablissement_id = p_etab AND s.foyer_id = p_foyer AND s.suspend_relances
                      AND s.debut <= p_jour AND (s.fin IS NULL OR s.fin > p_jour))
        OR EXISTS (SELECT 1 FROM public.ent_pay_surendettement u
                    WHERE u.etablissement_id = p_etab AND u.foyer_id = p_foyer AND u.statut IN ('ouvert', 'plan', 'mesures')
                      AND u.date_recevabilite <= p_jour);
$$;

-- ── Échéance gelée (R-P25) : règle **unique**, appelée par les relances, les lots, l'ancienne préparation, les plans et les dossiers ──
-- Une échéance antérieure ou égale à la recevabilité ne se réclame plus : ni pendant la procédure, ni après un effacement ou un
-- rétablissement personnel, qui éteignent la dette (la pièce reste `emise` : la perte se passe au socle 48).
CREATE OR REPLACE FUNCTION public.ent_pay_echeance_gelee(p_etab UUID, p_foyer UUID, p_echeance DATE) RETURNS boolean
LANGUAGE sql STABLE
SET search_path = pg_catalog, public, pg_temp
AS $$
    SELECT EXISTS (SELECT 1 FROM public.ent_pay_surendettement u
                    WHERE u.etablissement_id = p_etab AND u.foyer_id = p_foyer AND u.date_recevabilite >= p_echeance);
$$;

-- Un foyer n'est pas prélevé tant qu'une situation ouverte suspend (deuil, contestation…) ou qu'un plan d'apurement vit : code de
-- l'écart, NULL si rien ne s'y oppose.
CREATE OR REPLACE FUNCTION public.ent_pay_prelevement_suspendu(p_etab UUID, p_foyer UUID) RETURNS TEXT
LANGUAGE sql STABLE
SET search_path = pg_catalog, public, pg_temp
AS $$
    SELECT CASE
        WHEN EXISTS (SELECT 1 FROM public.ent_pay_situation s
                      WHERE s.etablissement_id = p_etab AND s.foyer_id = p_foyer AND s.suspend_relances AND s.fin IS NULL) THEN 'dossier_suspendu'
        WHEN EXISTS (SELECT 1 FROM public.ent_pay_plan p
                      WHERE p.etablissement_id = p_etab AND p.foyer_id = p_foyer AND p.statut IN ('actif', 'revocation_proposee')) THEN 'plan_apurement'
        END;
$$;

SELECT public.ent_rls_poser(ARRAY['ent_pay_surendettement']);
