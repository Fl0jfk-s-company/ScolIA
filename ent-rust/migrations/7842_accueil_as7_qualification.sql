-- Socle 14, AS7 : qualification d'un fait de la main courante par la direction (ajout seul, la dernière l'emporte).
-- Qualifier ne crée rien ailleurs : c'est une proposition (incident, information préoccupante, « Faits établissement »).

CREATE TABLE IF NOT EXISTS public.ent_accueil_mc_qualification (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    entree_id        UUID NOT NULL,
    qualification    TEXT NOT NULL CHECK (qualification IN
        ('trace', 'incident', 'information_preoccupante', 'faits_etablissement')),
    gravite          SMALLINT CHECK (gravite BETWEEN 1 AND 3),
    par              UUID NOT NULL REFERENCES public.ent_user (id),
    le               TIMESTAMPTZ NOT NULL,
    cree_le          TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
    FOREIGN KEY (etablissement_id, entree_id) REFERENCES public.ent_accueil_mc_entree (etablissement_id, id),
    CHECK ((qualification = 'faits_etablissement') = (gravite IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS ent_accueil_mc_qualification_idx
    ON public.ent_accueil_mc_qualification (etablissement_id, entree_id, cree_le DESC);

DROP TRIGGER IF EXISTS ent_accueil_mc_qualification_ajout_seul ON public.ent_accueil_mc_qualification;
CREATE TRIGGER ent_accueil_mc_qualification_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_accueil_mc_qualification
    FOR EACH ROW EXECUTE FUNCTION public.ent_accueil_ajout_seul();

SELECT public.ent_rls_poser(ARRAY['ent_accueil_mc_qualification']);
