-- 2447 — Socle 22, lot C3b : éléments du programme travaillés (`22_COMPETENCES.md` §17.3 CMP-143, CMP-144 ; R-C1).
-- Pour (classe, enseignement, période), le professeur indique ce qui a été travaillé ; cela figure au bilan périodique. Texte
-- borné ; chaque changement conserve l'ancienne valeur (déclencheur) ; aucune suppression. Aucune donnée d'élève. Additive,
-- rejouable, RLS. Aucune colonne JSON.

CREATE TABLE IF NOT EXISTS public.cmp_elements_travailles (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    classe_id UUID NOT NULL,
    matiere_id UUID NOT NULL,
    periode_id UUID NOT NULL REFERENCES public.ent_note_periode (id) ON DELETE RESTRICT,
    texte TEXT NOT NULL CHECK (char_length(texte) BETWEEN 1 AND 600),
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    auteur_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cmp_elements_travailles_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cmp_elements_travailles_cle_uq UNIQUE (etablissement_id, classe_id, matiere_id, periode_id),
    CONSTRAINT cmp_elements_travailles_classe_fk FOREIGN KEY (classe_id, etablissement_id)
        REFERENCES public.ent_classe (id, etablissement_id) ON DELETE RESTRICT,
    CONSTRAINT cmp_elements_travailles_matiere_fk FOREIGN KEY (etablissement_id, matiere_id)
        REFERENCES public.ent_matiere (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS cmp_elements_travailles_classe_idx
    ON public.cmp_elements_travailles (etablissement_id, classe_id, periode_id);

CREATE TABLE IF NOT EXISTS public.cmp_elements_travailles_historique (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    elements_id UUID NOT NULL,
    version INTEGER NOT NULL,
    texte TEXT NOT NULL,
    auteur_user_id UUID NOT NULL,
    saisi_le TIMESTAMPTZ NOT NULL,
    remplace_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cmp_elements_travailles_historique_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cmp_elements_travailles_historique_fk FOREIGN KEY (etablissement_id, elements_id)
        REFERENCES public.cmp_elements_travailles (etablissement_id, id) ON DELETE RESTRICT
);
DROP TRIGGER IF EXISTS cmp_elements_travailles_historique_garde ON public.cmp_elements_travailles_historique;
CREATE TRIGGER cmp_elements_travailles_historique_garde BEFORE UPDATE OR DELETE ON public.cmp_elements_travailles_historique
    FOR EACH ROW EXECUTE FUNCTION public.cmp_ajout_seul();

CREATE OR REPLACE FUNCTION public.cmp_elements_travailles_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'cmp_elements_travailles : ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.classe_id IS DISTINCT FROM OLD.classe_id OR NEW.matiere_id IS DISTINCT FROM OLD.matiere_id
       OR NEW.periode_id IS DISTINCT FROM OLD.periode_id THEN
        RAISE EXCEPTION 'cmp_elements_travailles : la classe, l''enseignement et la période ne changent pas' USING ERRCODE = '23514';
    END IF;
    -- L'auteur est le dernier à avoir changé le texte : il ne change pas sans lui.
    IF NEW.auteur_user_id IS DISTINCT FROM OLD.auteur_user_id AND NEW.texte IS NOT DISTINCT FROM OLD.texte THEN
        RAISE EXCEPTION 'cmp_elements_travailles : l''auteur ne change qu''avec le texte' USING ERRCODE = '23514';
    END IF;
    IF NEW.version < OLD.version THEN
        RAISE EXCEPTION 'cmp_elements_travailles : la version ne recule pas' USING ERRCODE = '23514';
    END IF;
    IF NEW.texte IS DISTINCT FROM OLD.texte THEN
        INSERT INTO public.cmp_elements_travailles_historique (etablissement_id, elements_id, version, texte, auteur_user_id, saisi_le)
        VALUES (OLD.etablissement_id, OLD.id, OLD.version, OLD.texte, OLD.auteur_user_id, OLD.modifie_le);
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS cmp_elements_travailles_garde ON public.cmp_elements_travailles;
CREATE TRIGGER cmp_elements_travailles_garde BEFORE UPDATE OR DELETE ON public.cmp_elements_travailles
    FOR EACH ROW EXECUTE FUNCTION public.cmp_elements_travailles_garde();

SELECT ent_rls_poser(ARRAY['cmp_elements_travailles', 'cmp_elements_travailles_historique']);
