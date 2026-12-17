-- 2744 — Socle 37 orientation, lot OR3 « entretiens d'orientation, rencontres obligatoires »
-- (`37_ORIENTATION.md` §8 ; ORI-150 à 159, R-OR20).
--
-- 1. `ent_ori_entretien` : demande → planifié → tenu (ou annulé) ; compte rendu minimal (points abordés, suites convenues) ;
--    la famille ne lit que les suites **publiées** (R-OR20).
-- 2. `ent_ori_rencontre_campagne` : une campagne de rencontres obligatoires par niveau et par année (3ᵉ, 2ᵈᵉ…), avec sa période.
-- 3. `ent_ori_rencontre` : une rencontre attendue par élève ; attendue → proposée → confirmée → faite, ou refusée par la famille,
--    ou impossible (motif obligatoire).
-- Additive et rejouable ; fonctions à `search_path` fixé ; RLS par `ent_rls_poser` ; aucune colonne JSON.

CREATE TABLE IF NOT EXISTS public.ent_ori_entretien (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    demande_par UUID NOT NULL,
    demande_origine TEXT NOT NULL CHECK (demande_origine IN ('famille', 'personnel')),
    motif TEXT NOT NULL CHECK (char_length(btrim(motif)) BETWEEN 1 AND 500),
    etat TEXT NOT NULL DEFAULT 'demande' CHECK (etat IN ('demande', 'planifie', 'tenu', 'annule')),
    responsable_user_id UUID,
    prevu_le TIMESTAMPTZ,
    lieu TEXT CHECK (lieu IS NULL OR char_length(btrim(lieu)) BETWEEN 1 AND 300),
    points_abordes TEXT CHECK (points_abordes IS NULL OR char_length(btrim(points_abordes)) BETWEEN 1 AND 1500),
    suites_convenues TEXT CHECK (suites_convenues IS NULL OR char_length(btrim(suites_convenues)) BETWEEN 1 AND 1500),
    suites_publiees BOOLEAN NOT NULL DEFAULT false,
    tenu_le TIMESTAMPTZ,
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ori_entretien_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ori_entretien_planifie_chk CHECK (etat NOT IN ('planifie', 'tenu') OR (responsable_user_id IS NOT NULL AND prevu_le IS NOT NULL)),
    CONSTRAINT ent_ori_entretien_tenu_chk CHECK ((etat = 'tenu') = (tenu_le IS NOT NULL)),
    CONSTRAINT ent_ori_entretien_suites_chk CHECK (NOT suites_publiees OR (etat = 'tenu' AND suites_convenues IS NOT NULL)),
    CONSTRAINT ent_ori_entretien_annee_fk FOREIGN KEY (etablissement_id, annee_id)
        REFERENCES public.ent_annee_scolaire (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ori_entretien_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_ori_entretien_eleve_idx ON public.ent_ori_entretien (etablissement_id, eleve_id, cree_le DESC);
CREATE INDEX IF NOT EXISTS ent_ori_entretien_etat_idx ON public.ent_ori_entretien (etablissement_id, annee_id, etat);

CREATE TABLE IF NOT EXISTS public.ent_ori_rencontre_campagne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    niveau_id UUID NOT NULL,
    periode_debut DATE NOT NULL,
    periode_fin DATE NOT NULL,
    ouverte_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ori_rencontre_campagne_periode_chk CHECK (periode_fin >= periode_debut),
    CONSTRAINT ent_ori_rencontre_campagne_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ori_rencontre_campagne_niveau_uq UNIQUE (etablissement_id, annee_id, niveau_id),
    CONSTRAINT ent_ori_rencontre_campagne_annee_fk FOREIGN KEY (etablissement_id, annee_id)
        REFERENCES public.ent_annee_scolaire (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ori_rencontre_campagne_niveau_fk FOREIGN KEY (niveau_id, etablissement_id)
        REFERENCES public.ent_niveau (id, etablissement_id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_ori_rencontre (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    etat TEXT NOT NULL DEFAULT 'attendue' CHECK (etat IN ('attendue', 'proposee', 'confirmee', 'faite', 'refusee', 'impossible')),
    prevue_le TIMESTAMPTZ,
    faite_le DATE,
    motif TEXT CHECK (motif IS NULL OR char_length(btrim(motif)) BETWEEN 1 AND 500),
    responsable_user_id UUID,
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ori_rencontre_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ori_rencontre_eleve_uq UNIQUE (etablissement_id, campagne_id, eleve_id),
    CONSTRAINT ent_ori_rencontre_motif_chk CHECK (etat NOT IN ('refusee', 'impossible') OR motif IS NOT NULL),
    CONSTRAINT ent_ori_rencontre_faite_chk CHECK ((etat = 'faite') = (faite_le IS NOT NULL)),
    CONSTRAINT ent_ori_rencontre_prevue_chk CHECK (etat NOT IN ('proposee', 'confirmee') OR prevue_le IS NOT NULL),
    CONSTRAINT ent_ori_rencontre_campagne_fk FOREIGN KEY (etablissement_id, campagne_id)
        REFERENCES public.ent_ori_rencontre_campagne (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ori_rencontre_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_ori_rencontre_eleve_idx ON public.ent_ori_rencontre (etablissement_id, eleve_id);

-- Garde des entretiens : l'élève et la demande ne changent pas ; l'état avance demande → planifié → tenu, ou vers annulé ;
-- un entretien tenu ou annulé ne se réécrit plus, sauf la publication des suites (faux → vrai, une fois) ; aucune suppression.
CREATE OR REPLACE FUNCTION public.ent_ori_entretien_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_ori_entretien : un entretien ne se supprime pas (annulez-le)' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.annee_id IS DISTINCT FROM OLD.annee_id
       OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id OR NEW.demande_par IS DISTINCT FROM OLD.demande_par
       OR NEW.demande_origine IS DISTINCT FROM OLD.demande_origine OR NEW.motif IS DISTINCT FROM OLD.motif OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'ent_ori_entretien : élève, demandeur et motif ne changent pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.etat = 'annule' THEN
        RAISE EXCEPTION 'ent_ori_entretien : un entretien annulé ne se modifie plus' USING ERRCODE = '23514';
    END IF;
    IF OLD.etat = 'tenu' THEN
        IF NEW.etat IS DISTINCT FROM 'tenu' OR NEW.points_abordes IS DISTINCT FROM OLD.points_abordes OR NEW.suites_convenues IS DISTINCT FROM OLD.suites_convenues
           OR NEW.responsable_user_id IS DISTINCT FROM OLD.responsable_user_id OR NEW.prevu_le IS DISTINCT FROM OLD.prevu_le
           OR NEW.tenu_le IS DISTINCT FROM OLD.tenu_le OR (OLD.suites_publiees AND NOT NEW.suites_publiees) THEN
            RAISE EXCEPTION 'ent_ori_entretien : un entretien tenu ne se réécrit plus (seule la publication des suites)' USING ERRCODE = '23514';
        END IF;
    END IF;
    IF NEW.etat IS DISTINCT FROM OLD.etat AND NOT (
           (OLD.etat = 'demande' AND NEW.etat IN ('planifie', 'annule'))
        OR (OLD.etat = 'planifie' AND NEW.etat IN ('tenu', 'annule'))) THEN
        RAISE EXCEPTION 'ent_ori_entretien : passage d''état interdit (% vers %)', OLD.etat, NEW.etat USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_ori_entretien_garde_trg ON public.ent_ori_entretien;
CREATE TRIGGER ent_ori_entretien_garde_trg BEFORE UPDATE OR DELETE ON public.ent_ori_entretien
    FOR EACH ROW EXECUTE FUNCTION public.ent_ori_entretien_garde();

-- Garde des campagnes : elles ne se suppriment ni ne se déplacent ; la période peut s'ajuster.
CREATE OR REPLACE FUNCTION public.ent_ori_rencontre_campagne_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_ori_rencontre_campagne : une campagne ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.annee_id IS DISTINCT FROM OLD.annee_id
       OR NEW.niveau_id IS DISTINCT FROM OLD.niveau_id OR NEW.ouverte_par IS DISTINCT FROM OLD.ouverte_par THEN
        RAISE EXCEPTION 'ent_ori_rencontre_campagne : année, niveau et auteur ne changent pas' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_ori_rencontre_campagne_garde_trg ON public.ent_ori_rencontre_campagne;
CREATE TRIGGER ent_ori_rencontre_campagne_garde_trg BEFORE UPDATE OR DELETE ON public.ent_ori_rencontre_campagne
    FOR EACH ROW EXECUTE FUNCTION public.ent_ori_rencontre_campagne_garde();

-- Garde des rencontres : une rencontre faite, refusée ou impossible est définitive ; avance attendue → proposée → confirmée → faite ;
-- aucune suppression ; élève et campagne ne changent pas.
CREATE OR REPLACE FUNCTION public.ent_ori_rencontre_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_ori_rencontre : une rencontre ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.campagne_id IS DISTINCT FROM OLD.campagne_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id THEN
        RAISE EXCEPTION 'ent_ori_rencontre : élève et campagne ne changent pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.etat IN ('faite', 'refusee', 'impossible') THEN
        RAISE EXCEPTION 'ent_ori_rencontre : une rencontre close ne se modifie plus' USING ERRCODE = '23514';
    END IF;
    IF NEW.etat IS DISTINCT FROM OLD.etat AND NOT (
           (OLD.etat = 'attendue' AND NEW.etat IN ('proposee', 'faite', 'refusee', 'impossible'))
        OR (OLD.etat = 'proposee' AND NEW.etat IN ('proposee', 'confirmee', 'faite', 'refusee', 'impossible'))
        OR (OLD.etat = 'confirmee' AND NEW.etat IN ('faite', 'impossible', 'proposee'))) THEN
        RAISE EXCEPTION 'ent_ori_rencontre : passage d''état interdit (% vers %)', OLD.etat, NEW.etat USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_ori_rencontre_garde_trg ON public.ent_ori_rencontre;
CREATE TRIGGER ent_ori_rencontre_garde_trg BEFORE UPDATE OR DELETE ON public.ent_ori_rencontre
    FOR EACH ROW EXECUTE FUNCTION public.ent_ori_rencontre_garde();

SELECT public.ent_rls_poser(ARRAY['ent_ori_entretien', 'ent_ori_rencontre_campagne', 'ent_ori_rencontre']);
