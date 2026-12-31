-- Socle 37, OR7 : mémoire du sort d'une appréciation proposée à la reprise (reprise ou écartée). Le texte vu au moment du geste
-- est gardé : si l'appréciation change ensuite, le rédacteur en est averti.
CREATE TABLE IF NOT EXISTS public.ent_ori_fiche_source_choix (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    annee_id UUID NOT NULL,
    appreciation_id UUID NOT NULL,
    choix TEXT NOT NULL CHECK (choix IN ('reprise', 'ecartee')),
    texte_vu TEXT NOT NULL,
    choisi_par UUID NOT NULL,
    choisi_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, eleve_id, annee_id, appreciation_id)
);
SELECT ent_rls_poser(ARRAY['ent_ori_fiche_source_choix']);
