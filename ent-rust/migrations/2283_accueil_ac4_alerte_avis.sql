-- Socle 14, AS10 (plage 2280–2299) : avis aux adultes pendant une alerte, signal d'un témoin, décisions de la cellule.
-- Réf. : docs/socles/14_ACCUEIL_SURETE.md §14.3, ACS-266, ACS-273, ACS-276. Additive et rejouable, RLS posée.

-- Réglage de l'établissement : prévenir les personnels à l'ouverture et à la levée d'une alerte (activé sans ligne).
CREATE TABLE IF NOT EXISTS public.ent_accueil_alerte_reglage (
    etablissement_id UUID PRIMARY KEY
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    prevenir_personnels BOOLEAN NOT NULL DEFAULT true,
    modifie_par UUID NOT NULL,
    modifie_le TIMESTAMPTZ NOT NULL
);

-- « Toute personne témoin… peut déclencher l'alarme » : signal immédiat à la direction, avec le lieu.
CREATE TABLE IF NOT EXISTS public.ent_accueil_danger (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    auteur_id UUID NOT NULL REFERENCES public.ent_user (id),
    kind TEXT NOT NULL CHECK (kind IN ('incendie', 'intrusion', 'confinement', 'evacuation', 'autre')),
    lieu TEXT NOT NULL CHECK (char_length(lieu) BETWEEN 1 AND 120),
    signale_le TIMESTAMPTZ NOT NULL,
    traite_par UUID,
    traite_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_accueil_danger_traite_ck CHECK ((traite_par IS NULL) = (traite_le IS NULL))
);
CREATE INDEX IF NOT EXISTS ent_accueil_danger_ouvert_idx
    ON public.ent_accueil_danger (etablissement_id, signale_le DESC) WHERE traite_le IS NULL;

-- Main courante de crise : une décision horodatée, ajout seul.
CREATE TABLE IF NOT EXISTS public.ent_accueil_decision (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    alerte_id UUID NOT NULL,
    auteur_id UUID NOT NULL REFERENCES public.ent_user (id),
    texte TEXT NOT NULL CHECK (char_length(texte) BETWEEN 1 AND 500),
    saisie_le TIMESTAMPTZ NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_accueil_decision_alerte_fk FOREIGN KEY (etablissement_id, alerte_id)
        REFERENCES public.ent_accueil_alerte (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_accueil_decision_alerte_idx
    ON public.ent_accueil_decision (etablissement_id, alerte_id, saisie_le);

DROP TRIGGER IF EXISTS ent_accueil_decision_ajout_seul ON public.ent_accueil_decision;
CREATE TRIGGER ent_accueil_decision_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_accueil_decision
    FOR EACH ROW EXECUTE FUNCTION public.ent_accueil_ajout_seul();
DROP TRIGGER IF EXISTS ent_accueil_decision_sans_truncate ON public.ent_accueil_decision;
CREATE TRIGGER ent_accueil_decision_sans_truncate BEFORE TRUNCATE ON public.ent_accueil_decision
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_accueil_ajout_seul();

SELECT public.ent_rls_poser(ARRAY['ent_accueil_alerte_reglage', 'ent_accueil_danger', 'ent_accueil_decision']);
