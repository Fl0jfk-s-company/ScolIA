-- 7762 — Socle 51, lot PBA4 : résultats de concours DÉCLARÉS (PBA-143), par l'étudiant ou par l'établissement. Jamais importés ni
-- calculés ; chaque nouvelle déclaration pour le même concours et la même école ajoute une version. Additive et rejouable.
CREATE TABLE IF NOT EXISTS public.ent_cpge_concours (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL REFERENCES public.ent_eleve (id),
    annee_id UUID NOT NULL REFERENCES public.ent_annee_scolaire (id),
    concours TEXT NOT NULL CHECK (char_length(btrim(concours)) BETWEEN 1 AND 120),
    ecole TEXT NOT NULL DEFAULT '' CHECK (char_length(ecole) <= 200),
    resultat TEXT NOT NULL CHECK (resultat IN ('admissible', 'non_admissible', 'liste_complementaire', 'admis', 'non_admis', 'integre')),
    version INTEGER NOT NULL CHECK (version >= 1),
    origine TEXT NOT NULL CHECK (origine IN ('etudiant', 'etablissement')),
    declare_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cpge_concours_version_uq UNIQUE (etablissement_id, eleve_id, annee_id, concours, ecole, version)
);
DROP TRIGGER IF EXISTS ent_cpge_concours_ajout_seul ON public.ent_cpge_concours;
CREATE TRIGGER ent_cpge_concours_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cpge_concours
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cpge_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_cpge_concours']);
