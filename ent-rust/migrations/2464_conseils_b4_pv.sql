-- 2464 — Socle 23, lot B4 : procès-verbal et synthèse pour les délégués (`23_BULLETINS.md` §7.4, §7.6, §21, BUL-148 à BUL-152).
-- Contenu : `cns_pv` (un procès-verbal par conseil : synthèse de la classe, interventions des délégués, brouillon puis validé par
-- le président) et `cns_synthese_delegues` (compte rendu anonyme pour les délégués des parents : aucune donnée individuelle).
-- Garde en base : une ligne ne s'écrit que pendant ou après la séance (`en_seance`, `tenu`, `reouvert`) ; une fois validée, elle
-- est figée (aucune modification) et ne se supprime pas (conservation du PV : Q-BU12, purge dédiée plus tard). `document_id`
-- attend le socle 7 (document émis immuable) : aucune clé étrangère tant qu'il n'est pas branché.
-- Aucun JSON, aucun BYTEA. Additive et rejouable. Les relations sont qualifiées `public.`.

CREATE TABLE IF NOT EXISTS public.cns_pv (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    conseil_id UUID NOT NULL,
    texte_synthese TEXT,
    interventions_delegues TEXT,
    etat TEXT NOT NULL DEFAULT 'brouillon',
    valide_par UUID REFERENCES public.ent_user (id),
    valide_le TIMESTAMPTZ,
    document_id UUID,
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    modifie_par UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cns_pv_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cns_pv_conseil_uq UNIQUE (etablissement_id, conseil_id),
    CONSTRAINT cns_pv_conseil_fk FOREIGN KEY (etablissement_id, conseil_id)
        REFERENCES public.cns_conseil (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT cns_pv_etat_chk CHECK (etat IN ('brouillon', 'valide')),
    CONSTRAINT cns_pv_synthese_chk CHECK (texte_synthese IS NULL OR char_length(btrim(texte_synthese)) BETWEEN 1 AND 4000),
    CONSTRAINT cns_pv_interventions_chk CHECK (interventions_delegues IS NULL OR char_length(btrim(interventions_delegues)) BETWEEN 1 AND 4000),
    CONSTRAINT cns_pv_valide_chk CHECK ((etat = 'valide') = (valide_par IS NOT NULL AND valide_le IS NOT NULL)),
    -- Un procès-verbal validé a sa synthèse de la classe.
    CONSTRAINT cns_pv_valide_synthese_chk CHECK (etat <> 'valide' OR texte_synthese IS NOT NULL)
);

CREATE TABLE IF NOT EXISTS public.cns_synthese_delegues (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    conseil_id UUID NOT NULL,
    texte TEXT NOT NULL,
    valide_par UUID REFERENCES public.ent_user (id),
    valide_le TIMESTAMPTZ,
    modifie_par UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cns_synthese_delegues_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cns_synthese_delegues_conseil_uq UNIQUE (etablissement_id, conseil_id),
    CONSTRAINT cns_synthese_delegues_conseil_fk FOREIGN KEY (etablissement_id, conseil_id)
        REFERENCES public.cns_conseil (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT cns_synthese_delegues_texte_chk CHECK (char_length(btrim(texte)) BETWEEN 1 AND 2000),
    CONSTRAINT cns_synthese_delegues_valide_chk CHECK ((valide_par IS NULL) = (valide_le IS NULL))
);

CREATE OR REPLACE FUNCTION public.cns_pv_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_etat TEXT;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION '% : un procès-verbal et sa synthèse ne se suppriment pas (conservation, purge dédiée)', TG_TABLE_NAME
            USING ERRCODE = '23514';
    END IF;
    SELECT etat INTO v_etat FROM public.cns_conseil WHERE etablissement_id = NEW.etablissement_id AND id = NEW.conseil_id FOR SHARE;
    IF v_etat IS NULL OR v_etat NOT IN ('en_seance', 'tenu', 'reouvert') THEN
        RAISE EXCEPTION '% : écriture possible pendant ou après la séance seulement (conseil %)', TG_TABLE_NAME, v_etat
            USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'UPDATE' THEN
        IF OLD.id IS DISTINCT FROM NEW.id OR OLD.etablissement_id IS DISTINCT FROM NEW.etablissement_id
           OR OLD.conseil_id IS DISTINCT FROM NEW.conseil_id OR OLD.cree_le IS DISTINCT FROM NEW.cree_le THEN
            RAISE EXCEPTION '% : le conseil ne change pas', TG_TABLE_NAME USING ERRCODE = '23514';
        END IF;
        IF OLD.valide_le IS NOT NULL THEN
            RAISE EXCEPTION '% : validé, il est figé', TG_TABLE_NAME USING ERRCODE = '23514';
        END IF;
    ELSE
        IF NEW.valide_le IS NOT NULL THEN
            RAISE EXCEPTION '% : une ligne naît en brouillon, elle se valide ensuite', TG_TABLE_NAME USING ERRCODE = '23514';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;

DROP TRIGGER IF EXISTS cns_pv_garde ON public.cns_pv;
CREATE TRIGGER cns_pv_garde BEFORE INSERT OR UPDATE OR DELETE ON public.cns_pv
    FOR EACH ROW EXECUTE FUNCTION public.cns_pv_garde();
DROP TRIGGER IF EXISTS cns_synthese_delegues_garde ON public.cns_synthese_delegues;
CREATE TRIGGER cns_synthese_delegues_garde BEFORE INSERT OR UPDATE OR DELETE ON public.cns_synthese_delegues
    FOR EACH ROW EXECUTE FUNCTION public.cns_pv_garde();

SELECT ent_rls_poser(ARRAY['cns_pv', 'cns_synthese_delegues']);
