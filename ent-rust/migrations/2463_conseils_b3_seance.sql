-- 2463 — Socle 23, lot B3 : la séance du conseil de classe (`23_BULLETINS.md` §7.4, §8.1, §21, §23.2).
-- Contenu : l'examen de chaque élève (`cns_examen` : appréciation du conseil, avis pour l'examen, proposition de passage,
-- redoublement ou orientation, versionné), ses mentions 0..n, son historique (ajout seul : chaque arrêt laisse sa version),
-- et la trace des « délégués sortis » (CE-87 : ajout seul). Première tranche : sans les avis sur les vœux ni sur les
-- spécialités (B4, lot de l'orientation) ni `proposition_destination_id` (B4).
-- Garde en base (R-B2) : un examen ne s'écrit que pendant la séance (`en_seance`) ou une réouverture motivée (`reouvert`) ;
-- passé `tenu`, rien ne bouge. La suppression n'est permise qu'une fois le conseil clos ou annulé (purge, §15).
-- Une proposition de redoublement porte son motif pédagogique (BUL-145). Une mention n'est jamais appliquée seule (R-V20) :
-- `proposee_par_regle` ne dit que d'où elle vient, la décision reste celle du président.
-- Aucun JSON, aucun BYTEA. Additive et rejouable. Les relations sont qualifiées `public.`.

-- ───────────────────────── 1. Examens ─────────────────────────
CREATE TABLE IF NOT EXISTS public.cns_examen (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    conseil_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    etat TEXT NOT NULL DEFAULT 'brouillon',
    appreciation_conseil TEXT,
    avis_examen TEXT,
    proposition_nature TEXT,
    proposition_motif TEXT,
    delegues_sortis BOOLEAN NOT NULL DEFAULT false,
    version INTEGER NOT NULL DEFAULT 0 CHECK (version >= 0),
    arrete_par UUID REFERENCES public.ent_user (id),
    arrete_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cns_examen_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cns_examen_eleve_uq UNIQUE (etablissement_id, conseil_id, eleve_id),
    CONSTRAINT cns_examen_conseil_fk FOREIGN KEY (etablissement_id, conseil_id)
        REFERENCES public.cns_conseil (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT cns_examen_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT cns_examen_etat_chk CHECK (etat IN ('brouillon', 'arrete')),
    CONSTRAINT cns_examen_appreciation_chk CHECK (appreciation_conseil IS NULL OR char_length(btrim(appreciation_conseil)) BETWEEN 1 AND 800),
    CONSTRAINT cns_examen_avis_chk CHECK (avis_examen IS NULL OR avis_examen IN ('tres_favorable', 'favorable', 'doit_faire_ses_preuves')),
    CONSTRAINT cns_examen_proposition_chk CHECK (proposition_nature IS NULL OR proposition_nature IN ('passage', 'redoublement', 'orientation', 'aucune')),
    -- BUL-145 : un redoublement proposé a son motif pédagogique ; les autres propositions n'en portent pas.
    CONSTRAINT cns_examen_motif_chk CHECK (
        COALESCE(proposition_nature = 'redoublement', false) = (proposition_motif IS NOT NULL)
        AND (proposition_motif IS NULL OR char_length(btrim(proposition_motif)) BETWEEN 1 AND 500)),
    CONSTRAINT cns_examen_arrete_chk CHECK ((etat = 'arrete') = (arrete_par IS NOT NULL AND arrete_le IS NOT NULL)),
    -- Un examen arrêté a au moins sa version 1 ; un brouillon (délégués sortis avant l'arrêt) est en version 0.
    CONSTRAINT cns_examen_version_chk CHECK ((etat = 'arrete') = (version >= 1))
);
CREATE INDEX IF NOT EXISTS cns_examen_conseil_idx ON public.cns_examen (etablissement_id, conseil_id);

CREATE TABLE IF NOT EXISTS public.cns_examen_mention (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    examen_id UUID NOT NULL,
    mention_type_id UUID NOT NULL,
    proposee_par_regle BOOLEAN NOT NULL DEFAULT false,
    CONSTRAINT cns_examen_mention_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cns_examen_mention_uq UNIQUE (etablissement_id, examen_id, mention_type_id),
    CONSTRAINT cns_examen_mention_examen_fk FOREIGN KEY (etablissement_id, examen_id)
        REFERENCES public.cns_examen (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT cns_examen_mention_type_fk FOREIGN KEY (etablissement_id, mention_type_id)
        REFERENCES public.cns_mention_type (etablissement_id, id) ON DELETE RESTRICT
);

-- ───────────────────────── 2. Historique (ajout seul) ─────────────────────────
CREATE TABLE IF NOT EXISTS public.cns_examen_historique (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    examen_id UUID NOT NULL,
    version INTEGER NOT NULL,
    appreciation_conseil TEXT,
    avis_examen TEXT,
    proposition_nature TEXT,
    proposition_motif TEXT,
    par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    motif TEXT,
    CONSTRAINT cns_examen_historique_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cns_examen_historique_version_uq UNIQUE (etablissement_id, examen_id, version),
    CONSTRAINT cns_examen_historique_examen_fk FOREIGN KEY (etablissement_id, examen_id)
        REFERENCES public.cns_examen (etablissement_id, id) ON DELETE RESTRICT
);
DROP TRIGGER IF EXISTS cns_examen_historique_garde ON public.cns_examen_historique;
CREATE TRIGGER cns_examen_historique_garde BEFORE UPDATE OR DELETE ON public.cns_examen_historique
    FOR EACH ROW EXECUTE FUNCTION public.cns_ajout_seul();

CREATE TABLE IF NOT EXISTS public.cns_examen_historique_mention (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    historique_id UUID NOT NULL,
    mention_type_id UUID NOT NULL,
    CONSTRAINT cns_examen_historique_mention_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cns_examen_historique_mention_uq UNIQUE (etablissement_id, historique_id, mention_type_id),
    CONSTRAINT cns_examen_historique_mention_hist_fk FOREIGN KEY (etablissement_id, historique_id)
        REFERENCES public.cns_examen_historique (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT cns_examen_historique_mention_type_fk FOREIGN KEY (etablissement_id, mention_type_id)
        REFERENCES public.cns_mention_type (etablissement_id, id) ON DELETE RESTRICT
);
DROP TRIGGER IF EXISTS cns_examen_historique_mention_garde ON public.cns_examen_historique_mention;
CREATE TRIGGER cns_examen_historique_mention_garde BEFORE UPDATE OR DELETE ON public.cns_examen_historique_mention
    FOR EACH ROW EXECUTE FUNCTION public.cns_ajout_seul();

-- ───────────────────────── 3. Délégués sortis (CE-87, ajout seul) ─────────────────────────
CREATE TABLE IF NOT EXISTS public.cns_delegues_sortie (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    conseil_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    sortis BOOLEAN NOT NULL,
    par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cns_delegues_sortie_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cns_delegues_sortie_conseil_fk FOREIGN KEY (etablissement_id, conseil_id)
        REFERENCES public.cns_conseil (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT cns_delegues_sortie_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS cns_delegues_sortie_idx ON public.cns_delegues_sortie (etablissement_id, conseil_id, eleve_id, le);
DROP TRIGGER IF EXISTS cns_delegues_sortie_garde ON public.cns_delegues_sortie;
CREATE TRIGGER cns_delegues_sortie_garde BEFORE UPDATE OR DELETE ON public.cns_delegues_sortie
    FOR EACH ROW EXECUTE FUNCTION public.cns_ajout_seul();

-- ───────────────────────── 4. Garde : écriture pendant la séance seulement (R-B2) ─────────────────────────
-- Table de rattachement au conseil : `cns_examen` et `cns_delegues_sortie` portent `conseil_id` ; les mentions et
-- l'historique passent par l'examen.
CREATE OR REPLACE FUNCTION public.cns_seance_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_etab UUID;
    v_conseil UUID;
    v_etat TEXT;
BEGIN
    v_etab := CASE WHEN TG_OP = 'DELETE' THEN OLD.etablissement_id ELSE NEW.etablissement_id END;
    IF TG_TABLE_NAME IN ('cns_examen', 'cns_delegues_sortie') THEN
        v_conseil := CASE WHEN TG_OP = 'DELETE' THEN OLD.conseil_id ELSE NEW.conseil_id END;
    ELSE
        SELECT e.conseil_id INTO v_conseil FROM public.cns_examen e
         WHERE e.etablissement_id = v_etab AND e.id = CASE WHEN TG_OP = 'DELETE' THEN OLD.examen_id ELSE NEW.examen_id END;
    END IF;
    SELECT etat INTO v_etat FROM public.cns_conseil WHERE etablissement_id = v_etab AND id = v_conseil FOR SHARE;
    IF TG_OP = 'DELETE' THEN
        -- Les mentions d'un examen se remplacent à chaque arrêt : leur suppression est permise pendant la séance.
        -- Elle n'est permise que dans la transaction qui réécrit l'examen (nouvelle version et historique).
        IF TG_TABLE_NAME = 'cns_examen_mention' THEN
            IF v_etat IN ('en_seance', 'reouvert') AND EXISTS (
                SELECT 1 FROM public.cns_examen x WHERE x.etablissement_id = OLD.etablissement_id AND x.id = OLD.examen_id
                   AND x.xmin::text::bigint = (txid_current() % 4294967296)) THEN
                RETURN OLD;
            END IF;
            RAISE EXCEPTION 'cns_examen_mention : suppression refusée hors de l''arrêt de l''examen en séance (conseil %)', v_etat
                USING ERRCODE = '23514';
        END IF;
        IF v_etat IS NULL OR v_etat NOT IN ('clos', 'annule') THEN
            RAISE EXCEPTION '% : pas de suppression avant la clôture du conseil (conseil %)', TG_TABLE_NAME, v_etat
                USING ERRCODE = '23514';
        END IF;
        RETURN OLD;
    END IF;
    IF v_etat IS NULL OR v_etat NOT IN ('en_seance', 'reouvert') THEN
        RAISE EXCEPTION '% : le conseil n''est pas en séance (conseil %)', TG_TABLE_NAME, v_etat USING ERRCODE = '23514';
    END IF;
    IF TG_TABLE_NAME = 'cns_examen' THEN
        IF TG_OP = 'UPDATE' THEN
            -- Le contenu ne change qu'avec une nouvelle version ; un examen arrêté ne redevient pas brouillon.
            IF (NEW.appreciation_conseil IS DISTINCT FROM OLD.appreciation_conseil OR NEW.avis_examen IS DISTINCT FROM OLD.avis_examen
                OR NEW.proposition_nature IS DISTINCT FROM OLD.proposition_nature OR NEW.proposition_motif IS DISTINCT FROM OLD.proposition_motif
                OR NEW.arrete_par IS DISTINCT FROM OLD.arrete_par OR NEW.etat IS DISTINCT FROM OLD.etat)
               AND NEW.version <> OLD.version + 1 THEN
                RAISE EXCEPTION 'cns_examen : tout changement de contenu est une nouvelle version (historique)' USING ERRCODE = '23514';
            END IF;
            IF OLD.etat = 'arrete' AND NEW.etat = 'brouillon' THEN
                RAISE EXCEPTION 'cns_examen : un examen arrêté ne redevient pas brouillon' USING ERRCODE = '23514';
            END IF;
            IF NEW.id IS DISTINCT FROM OLD.id
               OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.conseil_id IS DISTINCT FROM OLD.conseil_id
               OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id OR NEW.cree_le IS DISTINCT FROM OLD.cree_le
               OR NEW.version < OLD.version THEN
                RAISE EXCEPTION 'cns_examen : le conseil, l''élève et la création ne changent pas, la version ne recule pas'
                    USING ERRCODE = '23514';
            END IF;
        END IF;
    END IF;
    RETURN NEW;
END;
$$;

DROP TRIGGER IF EXISTS cns_examen_garde ON public.cns_examen;
CREATE TRIGGER cns_examen_garde BEFORE INSERT OR UPDATE OR DELETE ON public.cns_examen
    FOR EACH ROW EXECUTE FUNCTION public.cns_seance_garde();
DROP TRIGGER IF EXISTS cns_examen_mention_garde ON public.cns_examen_mention;
CREATE TRIGGER cns_examen_mention_garde BEFORE INSERT OR UPDATE OR DELETE ON public.cns_examen_mention
    FOR EACH ROW EXECUTE FUNCTION public.cns_seance_garde();
DROP TRIGGER IF EXISTS cns_delegues_sortie_seance_garde ON public.cns_delegues_sortie;
CREATE TRIGGER cns_delegues_sortie_seance_garde BEFORE INSERT ON public.cns_delegues_sortie
    FOR EACH ROW EXECUTE FUNCTION public.cns_seance_garde();
-- L'historique n'est écrit qu'avec son arrêt, donc en séance ; sa suppression est de toute façon interdite (ajout seul).
DROP TRIGGER IF EXISTS cns_examen_historique_seance_garde ON public.cns_examen_historique;
CREATE TRIGGER cns_examen_historique_seance_garde BEFORE INSERT ON public.cns_examen_historique
    FOR EACH ROW EXECUTE FUNCTION public.cns_seance_garde();

CREATE OR REPLACE FUNCTION public.cns_seance_garde_histmention() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_etat TEXT;
BEGIN
    SELECT c.etat INTO v_etat FROM public.cns_examen_historique h
      JOIN public.cns_examen x ON x.etablissement_id = h.etablissement_id AND x.id = h.examen_id AND x.version = h.version
      JOIN public.cns_conseil c ON c.etablissement_id = x.etablissement_id AND c.id = x.conseil_id
     WHERE h.etablissement_id = NEW.etablissement_id AND h.id = NEW.historique_id FOR SHARE OF c;
    IF v_etat IS NULL OR v_etat NOT IN ('en_seance', 'reouvert') THEN
        RAISE EXCEPTION 'cns_examen_historique_mention : seule la version courante d''un examen en séance reçoit des mentions'
            USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS cns_examen_historique_mention_seance_garde ON public.cns_examen_historique_mention;
CREATE TRIGGER cns_examen_historique_mention_seance_garde BEFORE INSERT ON public.cns_examen_historique_mention
    FOR EACH ROW EXECUTE FUNCTION public.cns_seance_garde_histmention();

SELECT ent_rls_poser(ARRAY['cns_examen', 'cns_examen_mention', 'cns_examen_historique', 'cns_examen_historique_mention', 'cns_delegues_sortie']);
