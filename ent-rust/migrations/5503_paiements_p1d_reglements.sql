-- 5503 — Socle 25 (paiements), lot P1d « règlements, reçus et quittances stockés » (`25_PAIEMENTS.md` §8, §15 ; PAY-153,
-- PAY-163, PAY-165, PAY-219 ; R-P3, R-P11, R-P18 ; CF-61).
--
-- * **Contre-passation d'un encaissement** : une ligne `ent_fac_encaissement` de montant négatif, qui désigne l'encaissement
--   corrigé (`contre_passe_id`) ; jamais de modification ni de suppression (déclencheur 520 inchangé). Les sommes de la
--   facture (reste dû, soldée ou non) restent donc de simples sommes.
-- * **Reçus et quittances stockés** (`ent_fin_recu`, `ent_fin_recu_ligne`) : objets immuables, numérotés, scellés par une
--   empreinte SHA-256 de leur contenu ; une quittance annulée l'est par une **pièce d'annulation**, jamais modifiée.
-- * **Annulation d'un règlement** (`ent_fin_reglement_annulation`) : une seule par règlement, motivée, en ajout seul ; erreur de
--   saisie (avant remise en banque) ou chèque impayé (R-transaction du guichet).
-- * Aucun JSON métier (D-036) ; aucun `ON DELETE CASCADE` ; RLS par `ent_rls_poser` ; fonctions à `search_path` fixé.
-- Additive et rejouable.

-- ── Contre-passation des encaissements ───────────────────────────────────────────────────────────────────────────────────
ALTER TABLE public.ent_fac_encaissement ADD COLUMN IF NOT EXISTS contre_passe_id UUID REFERENCES public.ent_fac_encaissement (id);
ALTER TABLE public.ent_fac_encaissement DROP CONSTRAINT IF EXISTS ent_fac_encaissement_montant_chk;
ALTER TABLE public.ent_fac_encaissement ADD CONSTRAINT ent_fac_encaissement_montant_chk CHECK (
    (montant_centimes > 0 AND contre_passe_id IS NULL) OR (montant_centimes < 0 AND contre_passe_id IS NOT NULL));
-- Un encaissement ne se contre-passe qu'une fois.
CREATE UNIQUE INDEX IF NOT EXISTS ent_fac_encaissement_contre_passe_uq
    ON public.ent_fac_encaissement (etablissement_id, contre_passe_id) WHERE contre_passe_id IS NOT NULL;

CREATE OR REPLACE FUNCTION public.ent_trg_encaissement_contre_passation() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_o RECORD;
BEGIN
    IF NEW.contre_passe_id IS NULL THEN
        RETURN NEW;
    END IF;
    SELECT * INTO v_o FROM public.ent_fac_encaissement
     WHERE etablissement_id = NEW.etablissement_id AND id = NEW.contre_passe_id;
    IF NOT FOUND OR v_o.contre_passe_id IS NOT NULL OR v_o.facture_id <> NEW.facture_id
       OR v_o.montant_centimes <> -NEW.montant_centimes OR v_o.reglement_id IS DISTINCT FROM NEW.reglement_id THEN
        RAISE EXCEPTION 'ent_fac_encaissement : une contre-passation reprend à l''opposé un encaissement, de la même facture et du même règlement'
            USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_fac_encaissement_contre_passation_trg ON public.ent_fac_encaissement;
CREATE TRIGGER ent_fac_encaissement_contre_passation_trg BEFORE INSERT ON public.ent_fac_encaissement
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_encaissement_contre_passation();

-- ── Reçus, quittances et pièces d'annulation ───────────────────────────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_fin_recu (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    foyer_id UUID NOT NULL REFERENCES public.ent_foyer (id),
    reglement_id UUID NOT NULL,
    facture_id UUID REFERENCES public.ent_fac_facture (id),
    nature TEXT NOT NULL CHECK (nature IN ('recu', 'quittance', 'annulation')),
    numero TEXT NOT NULL CHECK (char_length(numero) BETWEEN 2 AND 20),
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0),
    moyen TEXT NOT NULL CHECK (moyen IN ('especes', 'cheque', 'virement', 'cb', 'autre')),
    date_effet DATE NOT NULL,
    payeur_libelle TEXT CHECK (payeur_libelle IS NULL OR char_length(payeur_libelle) BETWEEN 1 AND 120),
    reference TEXT CHECK (reference IS NULL OR char_length(reference) <= 80),
    recu_annule_id UUID,
    empreinte TEXT NOT NULL CHECK (empreinte ~ '^[0-9a-f]{64}$'),
    emis_par UUID,
    emis_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_fin_recu_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_fin_recu_numero_uq UNIQUE (etablissement_id, numero),
    CONSTRAINT ent_fin_recu_reglement_fk FOREIGN KEY (etablissement_id, reglement_id)
        REFERENCES public.ent_fin_reglement (etablissement_id, id),
    CONSTRAINT ent_fin_recu_annule_fk FOREIGN KEY (etablissement_id, recu_annule_id)
        REFERENCES public.ent_fin_recu (etablissement_id, id),
    CONSTRAINT ent_fin_recu_forme_chk CHECK (
        (nature = 'recu' AND facture_id IS NULL AND recu_annule_id IS NULL)
        OR (nature = 'quittance' AND facture_id IS NOT NULL AND recu_annule_id IS NULL)
        OR (nature = 'annulation' AND recu_annule_id IS NOT NULL AND facture_id IS NULL))
);
-- Un seul reçu par règlement, une seule quittance par pièce soldée et par règlement, une seule pièce d'annulation par pièce.
CREATE UNIQUE INDEX IF NOT EXISTS ent_fin_recu_un_recu_uq
    ON public.ent_fin_recu (etablissement_id, reglement_id) WHERE nature = 'recu';
CREATE UNIQUE INDEX IF NOT EXISTS ent_fin_recu_quittance_uq
    ON public.ent_fin_recu (etablissement_id, reglement_id, facture_id) WHERE nature = 'quittance';
CREATE UNIQUE INDEX IF NOT EXISTS ent_fin_recu_annulation_uq
    ON public.ent_fin_recu (etablissement_id, recu_annule_id) WHERE nature = 'annulation';
CREATE INDEX IF NOT EXISTS ent_fin_recu_foyer_idx ON public.ent_fin_recu (etablissement_id, foyer_id, emis_le DESC);

CREATE TABLE IF NOT EXISTS public.ent_fin_recu_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    recu_id UUID NOT NULL,
    rang SMALLINT NOT NULL CHECK (rang BETWEEN 1 AND 500),
    facture_id UUID NOT NULL REFERENCES public.ent_fac_facture (id),
    facture_numero TEXT NOT NULL CHECK (char_length(facture_numero) BETWEEN 1 AND 40),
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0),
    reste_apres_centimes BIGINT NOT NULL CHECK (reste_apres_centimes >= 0),
    CONSTRAINT ent_fin_recu_ligne_uq UNIQUE (etablissement_id, recu_id, rang),
    CONSTRAINT ent_fin_recu_ligne_recu_fk FOREIGN KEY (etablissement_id, recu_id)
        REFERENCES public.ent_fin_recu (etablissement_id, id)
);

-- Annulation d'un règlement : une seule, motivée, en ajout seul.
CREATE TABLE IF NOT EXISTS public.ent_fin_reglement_annulation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    reglement_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('erreur_saisie', 'cheque_impaye')),
    motif TEXT NOT NULL CHECK (char_length(btrim(motif)) BETWEEN 5 AND 500),
    recu_id UUID NOT NULL,
    annule_par UUID NOT NULL,
    annule_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_fin_reglement_annulation_uq UNIQUE (etablissement_id, reglement_id),
    CONSTRAINT ent_fin_reglement_annulation_reglement_fk FOREIGN KEY (etablissement_id, reglement_id)
        REFERENCES public.ent_fin_reglement (etablissement_id, id),
    CONSTRAINT ent_fin_reglement_annulation_recu_fk FOREIGN KEY (etablissement_id, recu_id)
        REFERENCES public.ent_fin_recu (etablissement_id, id)
);

-- Reçus, lignes et annulations sont en ajout seul : jamais de modification, jamais de suppression.
CREATE OR REPLACE FUNCTION public.ent_fin_recu_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION '% : ajout seul (% interdit) ; une erreur se corrige par une pièce d''annulation', TG_TABLE_NAME, TG_OP
        USING ERRCODE = '23514';
END;
$$;
DROP TRIGGER IF EXISTS ent_fin_recu_ajout_seul_trg ON public.ent_fin_recu;
CREATE TRIGGER ent_fin_recu_ajout_seul_trg BEFORE UPDATE OR DELETE ON public.ent_fin_recu
    FOR EACH ROW EXECUTE FUNCTION public.ent_fin_recu_ajout_seul();
DROP TRIGGER IF EXISTS ent_fin_recu_ligne_ajout_seul_trg ON public.ent_fin_recu_ligne;
CREATE TRIGGER ent_fin_recu_ligne_ajout_seul_trg BEFORE UPDATE OR DELETE ON public.ent_fin_recu_ligne
    FOR EACH ROW EXECUTE FUNCTION public.ent_fin_recu_ajout_seul();
DROP TRIGGER IF EXISTS ent_fin_reglement_annulation_ajout_seul_trg ON public.ent_fin_reglement_annulation;
CREATE TRIGGER ent_fin_reglement_annulation_ajout_seul_trg BEFORE UPDATE OR DELETE ON public.ent_fin_reglement_annulation
    FOR EACH ROW EXECUTE FUNCTION public.ent_fin_recu_ajout_seul();

SELECT public.ent_rls_poser(ARRAY['ent_fin_recu', 'ent_fin_recu_ligne', 'ent_fin_reglement_annulation']);
