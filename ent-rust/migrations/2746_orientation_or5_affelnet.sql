-- 2746 — Socle 37 orientation, lot OR5 « Affelnet : campagne, vœux préparés, liste de saisie, résultats, inscription »
-- (`37_ORIENTATION.md` §10 ; ORI-200 à 219, R-OR11 à R-OR16, R-OR30).
--
-- 1. `ent_ori_aff_campagne` : une campagne par année (nombre maximal de vœux = paramètre, jamais codé).
-- 2. `ent_ori_aff_voeu` : vœu d'affectation d'un élève (rang, formation du catalogue) préparé par l'équipe ou déclaré par la famille.
-- 3. `ent_ori_aff_suivi` + `ent_ori_aff_trace` : « saisi dans Affelnet le … » (horodaté, par qui), saisie demandée par la famille ;
--    trace en ajout seul, correction motivée (COR-37). ScolIA ne prétend jamais avoir transmis (R-OR12).
-- 4. `ent_ori_aff_resultat` : résultat par élève et par tour (affecté, liste supplémentaire avec rang, non affecté) ; le dernier fait foi,
--    l'historique reste (R-OR14) ; une déclaration de la famille est marquée telle jusqu'à confirmation (R-OR30) ; inscription effective.
-- Additive et rejouable ; fonctions à `search_path` fixé ; RLS par `ent_rls_poser` ; aucune colonne JSON.

CREATE TABLE IF NOT EXISTS public.ent_ori_aff_campagne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    nb_voeux_max SMALLINT NOT NULL DEFAULT 10 CHECK (nb_voeux_max BETWEEN 1 AND 30),
    ouverte_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ori_aff_campagne_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ori_aff_campagne_annee_uq UNIQUE (etablissement_id, annee_id),
    CONSTRAINT ent_ori_aff_campagne_annee_fk FOREIGN KEY (etablissement_id, annee_id)
        REFERENCES public.ent_annee_scolaire (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_ori_aff_voeu (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    rang SMALLINT NOT NULL CHECK (rang BETWEEN 1 AND 30),
    formation_id UUID NOT NULL,
    origine TEXT NOT NULL CHECK (origine IN ('equipe', 'famille')),
    saisi_par UUID NOT NULL,
    demarche_faite_le DATE,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_le TIMESTAMPTZ,
    CONSTRAINT ent_ori_aff_voeu_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ori_aff_voeu_campagne_fk FOREIGN KEY (etablissement_id, campagne_id)
        REFERENCES public.ent_ori_aff_campagne (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ori_aff_voeu_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ori_aff_voeu_formation_fk FOREIGN KEY (etablissement_id, formation_id)
        REFERENCES public.ent_ori_formation_cible (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_ori_aff_voeu_rang_uq ON public.ent_ori_aff_voeu (etablissement_id, campagne_id, eleve_id, rang) WHERE retire_le IS NULL;
CREATE UNIQUE INDEX IF NOT EXISTS ent_ori_aff_voeu_formation_uq ON public.ent_ori_aff_voeu (etablissement_id, campagne_id, eleve_id, formation_id) WHERE retire_le IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_ori_aff_suivi (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    saisie_demandee BOOLEAN NOT NULL DEFAULT false,
    saisi_le TIMESTAMPTZ,
    saisi_par UUID,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, campagne_id, eleve_id),
    CONSTRAINT ent_ori_aff_suivi_saisie_chk CHECK ((saisi_le IS NULL) = (saisi_par IS NULL)),
    CONSTRAINT ent_ori_aff_suivi_campagne_fk FOREIGN KEY (etablissement_id, campagne_id)
        REFERENCES public.ent_ori_aff_campagne (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ori_aff_suivi_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_ori_aff_trace (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    action TEXT NOT NULL CHECK (action IN ('saisie', 'correction', 'demande')),
    motif TEXT CHECK (motif IS NULL OR char_length(btrim(motif)) BETWEEN 1 AND 500),
    par UUID NOT NULL,
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ori_aff_trace_motif_chk CHECK (action <> 'correction' OR motif IS NOT NULL),
    CONSTRAINT ent_ori_aff_trace_campagne_fk FOREIGN KEY (etablissement_id, campagne_id)
        REFERENCES public.ent_ori_aff_campagne (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ori_aff_trace_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_ori_aff_resultat (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    tour SMALLINT NOT NULL CHECK (tour BETWEEN 1 AND 3),
    issue TEXT NOT NULL CHECK (issue IN ('affecte', 'liste_supplementaire', 'non_affecte')),
    formation_id UUID,
    rang_liste SMALLINT CHECK (rang_liste IS NULL OR rang_liste BETWEEN 1 AND 9999),
    declare_par TEXT NOT NULL CHECK (declare_par IN ('secretariat', 'famille')),
    confirme_par UUID,
    confirme_le TIMESTAMPTZ,
    saisi_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_le TIMESTAMPTZ,
    inscrit_le DATE,
    inscription_declaree_par UUID,
    CONSTRAINT ent_ori_aff_resultat_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ori_aff_resultat_formation_chk CHECK ((issue = 'affecte') = (formation_id IS NOT NULL) OR issue = 'liste_supplementaire'),
    CONSTRAINT ent_ori_aff_resultat_rang_chk CHECK ((issue = 'liste_supplementaire') = (rang_liste IS NOT NULL)),
    CONSTRAINT ent_ori_aff_resultat_inscrit_chk CHECK (inscrit_le IS NULL OR issue = 'affecte'),
    CONSTRAINT ent_ori_aff_resultat_confirme_chk CHECK ((confirme_par IS NULL) = (confirme_le IS NULL)),
    CONSTRAINT ent_ori_aff_resultat_campagne_fk FOREIGN KEY (etablissement_id, campagne_id)
        REFERENCES public.ent_ori_aff_campagne (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ori_aff_resultat_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ori_aff_resultat_formation_fk FOREIGN KEY (etablissement_id, formation_id)
        REFERENCES public.ent_ori_formation_cible (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_ori_aff_resultat_actif_uq ON public.ent_ori_aff_resultat (etablissement_id, campagne_id, eleve_id, tour) WHERE retire_le IS NULL;

-- Garde de la campagne : année et auteur figés, aucune suppression (le nombre de vœux se règle).
CREATE OR REPLACE FUNCTION public.ent_ori_aff_campagne_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_ori_aff_campagne : une campagne ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.annee_id IS DISTINCT FROM OLD.annee_id
       OR NEW.ouverte_par IS DISTINCT FROM OLD.ouverte_par OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'ent_ori_aff_campagne : année et auteur ne changent pas' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_ori_aff_campagne_garde_trg ON public.ent_ori_aff_campagne;
CREATE TRIGGER ent_ori_aff_campagne_garde_trg BEFORE UPDATE OR DELETE ON public.ent_ori_aff_campagne
    FOR EACH ROW EXECUTE FUNCTION public.ent_ori_aff_campagne_garde();

-- Garde des vœux : aucune suppression ; seuls le retrait (une fois) et la démarche directe se posent ; le reste est figé.
CREATE OR REPLACE FUNCTION public.ent_ori_aff_voeu_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_ori_aff_voeu : un vœu se retire, il ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.campagne_id IS DISTINCT FROM OLD.campagne_id
       OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id OR NEW.rang IS DISTINCT FROM OLD.rang OR NEW.formation_id IS DISTINCT FROM OLD.formation_id
       OR NEW.origine IS DISTINCT FROM OLD.origine OR NEW.saisi_par IS DISTINCT FROM OLD.saisi_par OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'ent_ori_aff_voeu : rang, formation et origine ne changent pas (retirez et recréez)' USING ERRCODE = '23514';
    END IF;
    IF OLD.retire_le IS NOT NULL THEN
        RAISE EXCEPTION 'ent_ori_aff_voeu : un vœu retiré ne se modifie plus' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_ori_aff_voeu_garde_trg ON public.ent_ori_aff_voeu;
CREATE TRIGGER ent_ori_aff_voeu_garde_trg BEFORE UPDATE OR DELETE ON public.ent_ori_aff_voeu
    FOR EACH ROW EXECUTE FUNCTION public.ent_ori_aff_voeu_garde();

-- Garde du suivi : aucune suppression ; élève et campagne figés.
CREATE OR REPLACE FUNCTION public.ent_ori_aff_suivi_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_ori_aff_suivi : le suivi ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.campagne_id IS DISTINCT FROM OLD.campagne_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id THEN
        RAISE EXCEPTION 'ent_ori_aff_suivi : élève et campagne ne changent pas' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_ori_aff_suivi_garde_trg ON public.ent_ori_aff_suivi;
CREATE TRIGGER ent_ori_aff_suivi_garde_trg BEFORE UPDATE OR DELETE ON public.ent_ori_aff_suivi
    FOR EACH ROW EXECUTE FUNCTION public.ent_ori_aff_suivi_garde();

-- Trace : ajout seul.
CREATE OR REPLACE FUNCTION public.ent_ori_aff_trace_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION 'ent_ori_aff_trace : la trace est en ajout seul' USING ERRCODE = '23514';
END;
$$;
DROP TRIGGER IF EXISTS ent_ori_aff_trace_garde_trg ON public.ent_ori_aff_trace;
CREATE TRIGGER ent_ori_aff_trace_garde_trg BEFORE UPDATE OR DELETE ON public.ent_ori_aff_trace
    FOR EACH ROW EXECUTE FUNCTION public.ent_ori_aff_trace_garde();

-- Résultat : aucune suppression ; identité, issue, formation et rang figés (une correction remplace : retire_le puis nouvelle ligne) ;
-- seuls se posent le retrait, la confirmation et l'inscription effective (une fois) ; un résultat retiré ne bouge plus.
CREATE OR REPLACE FUNCTION public.ent_ori_aff_resultat_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_ori_aff_resultat : un résultat se remplace, il ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.campagne_id IS DISTINCT FROM OLD.campagne_id
       OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id OR NEW.tour IS DISTINCT FROM OLD.tour OR NEW.issue IS DISTINCT FROM OLD.issue
       OR NEW.formation_id IS DISTINCT FROM OLD.formation_id OR NEW.rang_liste IS DISTINCT FROM OLD.rang_liste
       OR NEW.declare_par IS DISTINCT FROM OLD.declare_par OR NEW.saisi_par IS DISTINCT FROM OLD.saisi_par OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'ent_ori_aff_resultat : le contenu d''un résultat ne change pas (remplacez-le)' USING ERRCODE = '23514';
    END IF;
    IF OLD.retire_le IS NOT NULL THEN
        RAISE EXCEPTION 'ent_ori_aff_resultat : un résultat remplacé ne se modifie plus' USING ERRCODE = '23514';
    END IF;
    IF OLD.inscrit_le IS NOT NULL AND (NEW.inscrit_le IS DISTINCT FROM OLD.inscrit_le OR NEW.inscription_declaree_par IS DISTINCT FROM OLD.inscription_declaree_par) THEN
        RAISE EXCEPTION 'ent_ori_aff_resultat : l''inscription effective se pose une fois' USING ERRCODE = '23514';
    END IF;
    IF OLD.confirme_le IS NOT NULL AND NEW.confirme_le IS DISTINCT FROM OLD.confirme_le THEN
        RAISE EXCEPTION 'ent_ori_aff_resultat : la confirmation se pose une fois' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_ori_aff_resultat_garde_trg ON public.ent_ori_aff_resultat;
CREATE TRIGGER ent_ori_aff_resultat_garde_trg BEFORE UPDATE OR DELETE ON public.ent_ori_aff_resultat
    FOR EACH ROW EXECUTE FUNCTION public.ent_ori_aff_resultat_garde();

SELECT public.ent_rls_poser(ARRAY['ent_ori_aff_campagne', 'ent_ori_aff_voeu', 'ent_ori_aff_suivi', 'ent_ori_aff_trace', 'ent_ori_aff_resultat']);
