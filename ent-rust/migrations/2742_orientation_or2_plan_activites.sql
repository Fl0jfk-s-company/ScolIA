-- 2742 — Socle 37 orientation, lot OR2 (allégé) « plan, activités, public, encadrants, participations »
-- (`37_ORIENTATION.md` §7, §23 ; ORI-101, 104, 120, 123 à 129, 139).
--
-- 1. `ent_ori_plan_niveau` : objectifs et demi-journées prévues par niveau et par année.
-- 2. `ent_ori_activite` : forum, intervention, visite… (états brouillon → publiée → tenue, ou annulée).
-- 3. `ent_ori_activite_public` : public imposé (niveau, classe, groupe ou élève) ; `ent_ori_activite_encadrant` : personnels.
-- 4. `ent_ori_participation` : un élève par activité ; imposé (calculé à la date), volontaire (capacité) ou en attente ;
--    présence pointée par l'encadrant.
-- Additive et rejouable ; fonctions à `search_path` fixé ; RLS par `ent_rls_poser` ; aucune colonne JSON.

CREATE TABLE IF NOT EXISTS public.ent_ori_plan_niveau (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    niveau_id UUID NOT NULL,
    objectifs TEXT CHECK (objectifs IS NULL OR char_length(btrim(objectifs)) BETWEEN 1 AND 1500),
    demi_journees_prevues SMALLINT NOT NULL DEFAULT 4 CHECK (demi_journees_prevues BETWEEN 0 AND 40),
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    modifie_par UUID,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, annee_id, niveau_id),
    CONSTRAINT ent_ori_plan_niveau_annee_fk FOREIGN KEY (etablissement_id, annee_id)
        REFERENCES public.ent_annee_scolaire (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ori_plan_niveau_niveau_fk FOREIGN KEY (niveau_id, etablissement_id)
        REFERENCES public.ent_niveau (id, etablissement_id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_ori_activite (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    type_id UUID NOT NULL,
    titre TEXT NOT NULL CHECK (char_length(btrim(titre)) BETWEEN 1 AND 200),
    description TEXT CHECK (description IS NULL OR char_length(btrim(description)) BETWEEN 1 AND 3000),
    debut TIMESTAMPTZ NOT NULL,
    fin TIMESTAMPTZ NOT NULL,
    lieu TEXT CHECK (lieu IS NULL OR char_length(btrim(lieu)) BETWEEN 1 AND 300),
    capacite INTEGER CHECK (capacite IS NULL OR capacite BETWEEN 1 AND 2000),
    mode_public TEXT NOT NULL CHECK (mode_public IN ('impose', 'volontaires')),
    compte_demi_journee BOOLEAN NOT NULL DEFAULT true,
    etat TEXT NOT NULL DEFAULT 'brouillon' CHECK (etat IN ('brouillon', 'publiee', 'tenue', 'annulee')),
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ori_activite_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ori_activite_ordre_chk CHECK (fin > debut),
    CONSTRAINT ent_ori_activite_annee_fk FOREIGN KEY (etablissement_id, annee_id)
        REFERENCES public.ent_annee_scolaire (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ori_activite_type_fk FOREIGN KEY (etablissement_id, type_id)
        REFERENCES public.ent_ori_type_activite (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_ori_activite_annee_idx ON public.ent_ori_activite (etablissement_id, annee_id, debut);

CREATE TABLE IF NOT EXISTS public.ent_ori_activite_public (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    activite_id UUID NOT NULL,
    niveau_id UUID,
    classe_id UUID,
    groupe_id UUID,
    eleve_id UUID,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ori_activite_public_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ori_activite_public_cible_chk CHECK (
        (niveau_id IS NOT NULL)::int + (classe_id IS NOT NULL)::int + (groupe_id IS NOT NULL)::int + (eleve_id IS NOT NULL)::int = 1),
    CONSTRAINT ent_ori_activite_public_activite_fk FOREIGN KEY (etablissement_id, activite_id)
        REFERENCES public.ent_ori_activite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ori_activite_public_niveau_fk FOREIGN KEY (niveau_id, etablissement_id)
        REFERENCES public.ent_niveau (id, etablissement_id) ON DELETE RESTRICT,
    CONSTRAINT ent_ori_activite_public_classe_fk FOREIGN KEY (classe_id, etablissement_id)
        REFERENCES public.ent_classe (id, etablissement_id) ON DELETE RESTRICT,
    CONSTRAINT ent_ori_activite_public_groupe_fk FOREIGN KEY (groupe_id, etablissement_id)
        REFERENCES public.ent_groupe (id, etablissement_id) ON DELETE RESTRICT,
    CONSTRAINT ent_ori_activite_public_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_ori_activite_public_cible_uq ON public.ent_ori_activite_public
    (etablissement_id, activite_id, COALESCE(niveau_id, classe_id, groupe_id, eleve_id));

CREATE TABLE IF NOT EXISTS public.ent_ori_activite_encadrant (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    activite_id UUID NOT NULL,
    user_id UUID NOT NULL,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ori_activite_encadrant_uq UNIQUE (etablissement_id, activite_id, user_id),
    CONSTRAINT ent_ori_activite_encadrant_activite_fk FOREIGN KEY (etablissement_id, activite_id)
        REFERENCES public.ent_ori_activite (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_ori_participation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    activite_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    inscription TEXT NOT NULL CHECK (inscription IN ('imposee', 'volontaire', 'attente')),
    presence TEXT NOT NULL DEFAULT 'inconnue' CHECK (presence IN ('inconnue', 'present', 'absent', 'excuse')),
    pointe_par UUID,
    pointe_le TIMESTAMPTZ,
    retire_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ori_participation_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ori_participation_eleve_uq UNIQUE (etablissement_id, activite_id, eleve_id),
    CONSTRAINT ent_ori_participation_activite_fk FOREIGN KEY (etablissement_id, activite_id)
        REFERENCES public.ent_ori_activite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ori_participation_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_ori_participation_eleve_idx ON public.ent_ori_participation (etablissement_id, eleve_id);

-- Garde des activités : une activité tenue ou annulée ne se réécrit plus (sauf l'annulation d'une publiée) ; l'état avance
-- brouillon → publiée → tenue, ou vers annulée ; aucune suppression.
CREATE OR REPLACE FUNCTION public.ent_ori_activite_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_ori_activite : une activité ne se supprime pas (annulez-la)' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.annee_id IS DISTINCT FROM OLD.annee_id OR NEW.cree_par IS DISTINCT FROM OLD.cree_par OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'ent_ori_activite : année et auteur ne changent pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.etat IN ('tenue', 'annulee') THEN
        RAISE EXCEPTION 'ent_ori_activite : une activité tenue ou annulée ne se modifie plus' USING ERRCODE = '23514';
    END IF;
    IF NEW.etat IS DISTINCT FROM OLD.etat AND NOT (
           (OLD.etat = 'brouillon' AND NEW.etat IN ('publiee', 'annulee'))
        OR (OLD.etat = 'publiee' AND NEW.etat IN ('tenue', 'annulee'))) THEN
        RAISE EXCEPTION 'ent_ori_activite : passage d''état interdit (% vers %)', OLD.etat, NEW.etat USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_ori_activite_garde_trg ON public.ent_ori_activite;
CREATE TRIGGER ent_ori_activite_garde_trg BEFORE UPDATE OR DELETE ON public.ent_ori_activite
    FOR EACH ROW EXECUTE FUNCTION public.ent_ori_activite_garde();

-- Garde du public et des encadrants : seulement sur une activité en brouillon ou publiée.
CREATE OR REPLACE FUNCTION public.ent_ori_activite_enfant_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_etat TEXT;
    v_etab UUID;
    v_act UUID;
BEGIN
    v_etab := COALESCE(NEW.etablissement_id, OLD.etablissement_id);
    v_act := COALESCE(NEW.activite_id, OLD.activite_id);
    SELECT a.etat INTO v_etat FROM public.ent_ori_activite a WHERE a.etablissement_id = v_etab AND a.id = v_act;
    IF v_etat IS DISTINCT FROM 'brouillon' AND v_etat IS DISTINCT FROM 'publiee' THEN
        RAISE EXCEPTION '% : l''activité n''est plus modifiable', TG_TABLE_NAME USING ERRCODE = '23514';
    END IF;
    RETURN COALESCE(NEW, OLD);
END;
$$;
DROP TRIGGER IF EXISTS ent_ori_activite_public_garde_trg ON public.ent_ori_activite_public;
CREATE TRIGGER ent_ori_activite_public_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_ori_activite_public
    FOR EACH ROW EXECUTE FUNCTION public.ent_ori_activite_enfant_garde();
DROP TRIGGER IF EXISTS ent_ori_activite_encadrant_garde_trg ON public.ent_ori_activite_encadrant;
CREATE TRIGGER ent_ori_activite_encadrant_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_ori_activite_encadrant
    FOR EACH ROW EXECUTE FUNCTION public.ent_ori_activite_enfant_garde();

-- Garde des participations : l'activité est publiée (ou tenue pour pointer) ; capacité tenue pour les volontaires ;
-- une présence ne se pointe que sur une activité publiée ou tenue et pas pour un élève en attente ; aucune suppression.
CREATE OR REPLACE FUNCTION public.ent_ori_participation_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_etat TEXT;
    v_cap INTEGER;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_ori_participation : une participation se retire (retire_le), elle ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'UPDATE' AND (NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.activite_id IS DISTINCT FROM OLD.activite_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id) THEN
        RAISE EXCEPTION 'ent_ori_participation : l''activité et l''élève ne changent pas' USING ERRCODE = '23514';
    END IF;
    SELECT a.etat, a.capacite INTO v_etat, v_cap FROM public.ent_ori_activite a WHERE a.etablissement_id = NEW.etablissement_id AND a.id = NEW.activite_id;
    IF v_etat IS DISTINCT FROM 'publiee' AND NOT (TG_OP = 'UPDATE' AND v_etat = 'tenue' AND NEW.presence IS DISTINCT FROM OLD.presence) THEN
        RAISE EXCEPTION 'ent_ori_participation : l''activité n''est pas publiée' USING ERRCODE = '23514';
    END IF;
    IF NEW.presence <> 'inconnue' AND (NEW.inscription = 'attente' OR NEW.retire_le IS NOT NULL) THEN
        RAISE EXCEPTION 'ent_ori_participation : pas de présence pour un élève en attente ou retiré' USING ERRCODE = '23514';
    END IF;
    IF NEW.inscription = 'volontaire' AND NEW.retire_le IS NULL AND v_cap IS NOT NULL
       AND (TG_OP = 'INSERT' OR OLD.inscription <> 'volontaire' OR OLD.retire_le IS NOT NULL)
       AND (SELECT count(*) FROM public.ent_ori_participation p WHERE p.etablissement_id = NEW.etablissement_id AND p.activite_id = NEW.activite_id
              AND p.inscription = 'volontaire' AND p.retire_le IS NULL AND p.id <> NEW.id) >= v_cap THEN
        RAISE EXCEPTION 'ent_ori_participation : l''activité est complète' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_ori_participation_garde_trg ON public.ent_ori_participation;
CREATE TRIGGER ent_ori_participation_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_ori_participation
    FOR EACH ROW EXECUTE FUNCTION public.ent_ori_participation_garde();

SELECT public.ent_rls_poser(ARRAY['ent_ori_plan_niveau', 'ent_ori_activite', 'ent_ori_activite_public', 'ent_ori_activite_encadrant', 'ent_ori_participation']);
