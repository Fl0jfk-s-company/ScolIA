-- 5509 — Socle 25 (paiements), lot P6a « parcours de relance gradué et situations » (`25_PAIEMENTS.md` §9 ; R-F20, R-P14, S-176).
-- Aucun JSON, aucun CASCADE, RLS.
--
-- Une **situation** est choisie par la comptabilité (jamais déduite par l'IA) pour un foyer : oubli, contestation, plan,
-- difficulté, deuil, conflit parental, procédure. Elle est **ajoutée** puis, un jour, **close** : rien d'autre ne change, rien ne
-- se supprime. Toute situation autre que « oubli » **suspend les relances** du foyer (proposition comme confirmation) : la
-- fonction `ent_pay_relances_suspendues` (P4) la prend désormais en compte (la clôture lève la suspension le jour même), à côté de la pause de 10 jours après un remboursement.

CREATE TABLE IF NOT EXISTS public.ent_pay_situation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    numero BIGINT NOT NULL CHECK (numero >= 1),
    foyer_id UUID NOT NULL REFERENCES public.ent_foyer (id),
    code TEXT NOT NULL CHECK (code IN ('oubli', 'contestation', 'plan', 'difficulte', 'deuil', 'conflit_parental', 'procedure')),
    suspend_relances BOOLEAN NOT NULL,
    motif TEXT NOT NULL CHECK (length(btrim(motif)) BETWEEN 1 AND 300),
    debut DATE NOT NULL,
    fin DATE,
    ouverte_par UUID NOT NULL REFERENCES public.ent_user (id),
    ouverte_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    close_par UUID REFERENCES public.ent_user (id),
    close_le TIMESTAMPTZ,
    motif_cloture TEXT CHECK (motif_cloture IS NULL OR length(btrim(motif_cloture)) BETWEEN 1 AND 300),
    CONSTRAINT ent_pay_situation_numero_uq UNIQUE (etablissement_id, numero),
    -- Une situation qui ne suspend rien, c'est « oubli » et seulement lui.
    CONSTRAINT ent_pay_situation_suspend_chk CHECK (suspend_relances = (code <> 'oubli')),
    CONSTRAINT ent_pay_situation_cloture_chk CHECK (
        (fin IS NULL AND close_par IS NULL AND close_le IS NULL AND motif_cloture IS NULL)
        OR (fin IS NOT NULL AND close_par IS NOT NULL AND close_le IS NOT NULL AND motif_cloture IS NOT NULL AND fin >= debut))
);
-- Une seule situation ouverte par foyer et par code.
CREATE UNIQUE INDEX IF NOT EXISTS ent_pay_situation_ouverte_uq ON public.ent_pay_situation (etablissement_id, foyer_id, code) WHERE fin IS NULL;
CREATE INDEX IF NOT EXISTS ent_pay_situation_foyer_idx ON public.ent_pay_situation (etablissement_id, foyer_id, debut DESC);

CREATE OR REPLACE FUNCTION public.ent_pay_situation_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_pay_situation : suppression interdite' USING ERRCODE = '23514';
    END IF;
    IF OLD.fin IS NOT NULL THEN
        RAISE EXCEPTION 'ent_pay_situation : une situation close ne change plus' USING ERRCODE = '23514';
    END IF;
    IF NEW.id <> OLD.id OR NEW.etablissement_id <> OLD.etablissement_id OR NEW.numero <> OLD.numero OR NEW.foyer_id <> OLD.foyer_id
       OR NEW.code <> OLD.code OR NEW.suspend_relances <> OLD.suspend_relances OR NEW.motif <> OLD.motif OR NEW.debut <> OLD.debut
       OR NEW.ouverte_par <> OLD.ouverte_par OR NEW.ouverte_le <> OLD.ouverte_le THEN
        RAISE EXCEPTION 'ent_pay_situation : seule la clôture évolue' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_pay_situation_garde_trg ON public.ent_pay_situation;
CREATE TRIGGER ent_pay_situation_garde_trg BEFORE UPDATE OR DELETE ON public.ent_pay_situation
    FOR EACH ROW EXECUTE FUNCTION public.ent_pay_situation_garde();

-- ── Relances suspendues : remboursement récent (P4) **ou** situation ouverte qui suspend (P6a) ───────────────────
CREATE OR REPLACE FUNCTION public.ent_pay_relances_suspendues(p_etab UUID, p_foyer UUID, p_jour DATE) RETURNS boolean
LANGUAGE sql STABLE
SET search_path = pg_catalog, public, pg_temp
AS $$
    SELECT EXISTS (SELECT 1 FROM public.ent_pay_rtransaction r
                    WHERE r.etablissement_id = p_etab AND r.foyer_id = p_foyer AND r.type = 'refund'
                      AND r.pause_relances_jusqu IS NOT NULL AND r.pause_relances_jusqu >= p_jour)
        OR EXISTS (SELECT 1 FROM public.ent_pay_situation s
                    WHERE s.etablissement_id = p_etab AND s.foyer_id = p_foyer AND s.suspend_relances
                      AND s.debut <= p_jour AND (s.fin IS NULL OR s.fin > p_jour));
$$;

SELECT public.ent_rls_poser(ARRAY['ent_pay_situation']);
