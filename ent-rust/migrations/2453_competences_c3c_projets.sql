-- 2453 — Socle 22, lot C3c : projets du bilan périodique — EPI, AP, parcours (`22_COMPETENCES.md` §17.3 CMP-116, CMP-145).
-- Un projet de l'année (nature, thématique, intitulé), les cours qui le portent et les élèves rattachés (avec dates).
-- Un projet ne se supprime pas (on le clôt par `au`, avec qui et quand) ; le rattachement d'un élève se clôt, il ne
-- s'efface pas. Une clôture ne se rouvre pas. Additive, rejouable, RLS. Aucune colonne JSON. Réserve 2451–2456.

CREATE TABLE IF NOT EXISTS public.cmp_projet (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('epi', 'ap', 'parcours_avenir', 'parcours_citoyen', 'peac', 'parcours_sante', 'autre')),
    thematique TEXT CHECK (thematique IS NULL OR char_length(thematique) BETWEEN 1 AND 120),
    intitule TEXT NOT NULL CHECK (char_length(intitule) BETWEEN 1 AND 160),
    description TEXT NOT NULL DEFAULT '' CHECK (char_length(description) <= 600),
    du DATE NOT NULL,
    au DATE,
    clos_par UUID,
    clos_le TIMESTAMPTZ,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cmp_projet_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cmp_projet_dates_ck CHECK (au IS NULL OR au >= du),
    CONSTRAINT cmp_projet_cloture_ck CHECK ((clos_le IS NULL) = (clos_par IS NULL) AND (clos_le IS NULL OR au IS NOT NULL)),
    CONSTRAINT cmp_projet_annee_fk FOREIGN KEY (etablissement_id, annee_id)
        REFERENCES public.ent_annee_scolaire (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS cmp_projet_annee_idx ON public.cmp_projet (etablissement_id, annee_id, nature);

CREATE TABLE IF NOT EXISTS public.cmp_projet_cours (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    projet_id UUID NOT NULL,
    cours_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cmp_projet_cours_uq UNIQUE (etablissement_id, projet_id, cours_id),
    CONSTRAINT cmp_projet_cours_projet_fk FOREIGN KEY (etablissement_id, projet_id)
        REFERENCES public.cmp_projet (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT cmp_projet_cours_cours_fk FOREIGN KEY (cours_id, etablissement_id)
        REFERENCES public.ent_cours (id, etablissement_id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.cmp_projet_eleve (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    projet_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    du DATE NOT NULL,
    au DATE,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cmp_projet_eleve_uq UNIQUE (etablissement_id, projet_id, eleve_id, du),
    CONSTRAINT cmp_projet_eleve_dates_ck CHECK (au IS NULL OR au >= du),
    CONSTRAINT cmp_projet_eleve_projet_fk FOREIGN KEY (etablissement_id, projet_id)
        REFERENCES public.cmp_projet (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT cmp_projet_eleve_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS cmp_projet_eleve_eleve_idx ON public.cmp_projet_eleve (etablissement_id, eleve_id);

CREATE OR REPLACE FUNCTION public.cmp_projet_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION '% : ne se supprime pas (on le clôt par sa date de fin)', TG_TABLE_NAME USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.cree_par IS DISTINCT FROM OLD.cree_par THEN
        RAISE EXCEPTION '% : identité et auteur ne changent pas', TG_TABLE_NAME USING ERRCODE = '23514';
    END IF;
    IF OLD.au IS NOT NULL AND (NEW.au IS NULL OR NEW.au > OLD.au) THEN
        RAISE EXCEPTION '% : une date de fin ne recule pas (pas de réouverture)', TG_TABLE_NAME USING ERRCODE = '23514';
    END IF;
    IF TG_TABLE_NAME = 'cmp_projet' THEN
        IF OLD.clos_le IS NOT NULL AND (NEW.au IS DISTINCT FROM OLD.au OR NEW.clos_le IS DISTINCT FROM OLD.clos_le
            OR NEW.clos_par IS DISTINCT FROM OLD.clos_par) THEN
            RAISE EXCEPTION 'cmp_projet : la clôture ne change plus' USING ERRCODE = '23514';
        END IF;
        IF NEW.annee_id IS DISTINCT FROM OLD.annee_id THEN
            RAISE EXCEPTION 'cmp_projet : l''année ne change pas' USING ERRCODE = '23514';
        END IF;
    ELSE
        IF NEW.eleve_id IS DISTINCT FROM OLD.eleve_id OR NEW.projet_id IS DISTINCT FROM OLD.projet_id OR NEW.du IS DISTINCT FROM OLD.du THEN
            RAISE EXCEPTION 'cmp_projet_eleve : élève, projet et début ne changent pas' USING ERRCODE = '23514';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS cmp_projet_garde ON public.cmp_projet;
CREATE TRIGGER cmp_projet_garde BEFORE UPDATE OR DELETE ON public.cmp_projet
    FOR EACH ROW EXECUTE FUNCTION public.cmp_projet_garde();
DROP TRIGGER IF EXISTS cmp_projet_eleve_garde ON public.cmp_projet_eleve;
CREATE TRIGGER cmp_projet_eleve_garde BEFORE UPDATE OR DELETE ON public.cmp_projet_eleve
    FOR EACH ROW EXECUTE FUNCTION public.cmp_projet_garde();
DROP TRIGGER IF EXISTS cmp_projet_cours_garde ON public.cmp_projet_cours;
CREATE TRIGGER cmp_projet_cours_garde BEFORE UPDATE ON public.cmp_projet_cours
    FOR EACH ROW EXECUTE FUNCTION public.cmp_ajout_seul();

SELECT ent_rls_poser(ARRAY['cmp_projet', 'cmp_projet_cours', 'cmp_projet_eleve']);
