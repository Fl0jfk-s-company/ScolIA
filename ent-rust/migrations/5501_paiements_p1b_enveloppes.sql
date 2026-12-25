-- 5501 — Socle 25 (paiements), lot P1b « enveloppes de l'accueil » (`25_PAIEMENTS.md` §8, §15.5 ; PAY-156, PAY-157 ;
-- CF-62 ; R-P18).
--
-- L'accueil reçoit une enveloppe (chèque, espèces, autre) : il l'enregistre « à remettre » avec le montant déclaré et un
-- payeur présumé ; la comptabilité la **réceptionne** en comptant (un écart déclenche une alerte) puis saisit le règlement.
-- La chaîne est tracée : une enveloppe ne change qu'une fois (à remettre → réceptionnée ou annulée), jamais supprimée.
-- Aucun JSON ; clés composites par établissement ; RLS par `ent_rls_poser` ; fonction à `search_path` fixé.

CREATE TABLE IF NOT EXISTS public.ent_fin_enveloppe (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    compte_id UUID,
    moyen TEXT NOT NULL CHECK (moyen IN ('cheque', 'especes', 'autre')),
    montant_declare_centimes BIGINT NOT NULL CHECK (montant_declare_centimes BETWEEN 1 AND 100000000),
    -- Numéro du reçu d'accueil remis au déposant (preuve en cas d'écart, CF-62).
    numero_recu INTEGER NOT NULL CHECK (numero_recu > 0),
    statut TEXT NOT NULL DEFAULT 'a_remettre' CHECK (statut IN ('a_remettre', 'receptionnee', 'annulee')),
    recue_par UUID NOT NULL,
    recue_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    receptionnee_par UUID,
    receptionnee_le TIMESTAMPTZ,
    montant_compte_centimes BIGINT CHECK (montant_compte_centimes IS NULL OR montant_compte_centimes >= 0),
    motif_ecart TEXT CHECK (motif_ecart IS NULL OR length(btrim(motif_ecart)) BETWEEN 3 AND 300),
    annulee_par UUID,
    annulee_le TIMESTAMPTZ,
    motif_annulation TEXT CHECK (motif_annulation IS NULL OR length(btrim(motif_annulation)) BETWEEN 3 AND 300),
    CONSTRAINT ent_fin_enveloppe_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_fin_enveloppe_recu_uq UNIQUE (etablissement_id, numero_recu),
    CONSTRAINT ent_fin_enveloppe_compte_fk FOREIGN KEY (etablissement_id, compte_id)
        REFERENCES public.ent_fin_compte (etablissement_id, id),
    CONSTRAINT ent_fin_enveloppe_especes_chk CHECK (moyen <> 'especes' OR montant_declare_centimes <= 100000),
    CONSTRAINT ent_fin_enveloppe_etapes_chk CHECK (
        (statut = 'a_remettre' AND receptionnee_le IS NULL AND annulee_le IS NULL AND montant_compte_centimes IS NULL)
        OR (statut = 'receptionnee' AND receptionnee_le IS NOT NULL AND receptionnee_par IS NOT NULL
            AND montant_compte_centimes IS NOT NULL AND annulee_le IS NULL
            AND (montant_compte_centimes = montant_declare_centimes OR motif_ecart IS NOT NULL))
        OR (statut = 'annulee' AND annulee_le IS NOT NULL AND annulee_par IS NOT NULL AND motif_annulation IS NOT NULL
            AND receptionnee_le IS NULL))
);
CREATE INDEX IF NOT EXISTS ent_fin_enveloppe_statut_idx
    ON public.ent_fin_enveloppe (etablissement_id, statut, recue_le DESC);

CREATE OR REPLACE FUNCTION public.ent_fin_enveloppe_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_fin_enveloppe : une enveloppe ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'INSERT' THEN
        IF NEW.statut <> 'a_remettre' THEN
            RAISE EXCEPTION 'ent_fin_enveloppe : une enveloppe naît à remettre' USING ERRCODE = '23514';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.compte_id IS DISTINCT FROM OLD.compte_id OR NEW.moyen IS DISTINCT FROM OLD.moyen
       OR NEW.montant_declare_centimes IS DISTINCT FROM OLD.montant_declare_centimes
       OR NEW.numero_recu IS DISTINCT FROM OLD.numero_recu OR NEW.recue_par IS DISTINCT FROM OLD.recue_par
       OR NEW.recue_le IS DISTINCT FROM OLD.recue_le
       OR OLD.statut <> 'a_remettre' OR NEW.statut NOT IN ('receptionnee', 'annulee') THEN
        RAISE EXCEPTION 'ent_fin_enveloppe : seule la réception ou l''annulation d''une enveloppe à remettre s''écrit'
            USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_fin_enveloppe_garde_trg ON public.ent_fin_enveloppe;
CREATE TRIGGER ent_fin_enveloppe_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_fin_enveloppe
    FOR EACH ROW EXECUTE FUNCTION public.ent_fin_enveloppe_garde();

SELECT public.ent_rls_poser(ARRAY['ent_fin_enveloppe']);
