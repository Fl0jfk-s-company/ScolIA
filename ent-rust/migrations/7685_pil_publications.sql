-- 7685 — Socle 47 (pilotage) : « L'établissement en chiffres » (`47_PILOTAGE.md` §13.4). La direction compose une page à partir
-- d'indicateurs non sensibles, à l'échelle de l'établissement ; les valeurs sont figées à la publication. Une publication se retire,
-- elle ne s'efface pas et ne se corrige pas. Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.pil_publication (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    periode_id UUID NOT NULL,
    titre TEXT NOT NULL CHECK (char_length(btrim(titre)) BETWEEN 3 AND 150),
    presentation TEXT NOT NULL DEFAULT '' CHECK (char_length(presentation) <= 2000),
    publiee_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    publiee_par_user_id UUID NOT NULL,
    retiree_le TIMESTAMPTZ,
    retiree_par_user_id UUID,
    CONSTRAINT pil_publication_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT pil_publication_periode_fk FOREIGN KEY (etablissement_id, periode_id) REFERENCES public.pil_periode (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS pil_publication_idx ON public.pil_publication (etablissement_id, publiee_le DESC);

CREATE TABLE IF NOT EXISTS public.pil_publication_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    publication_id UUID NOT NULL,
    indicateur_code TEXT NOT NULL CHECK (char_length(indicateur_code) BETWEEN 1 AND 80),
    libelle TEXT NOT NULL CHECK (char_length(libelle) BETWEEN 1 AND 300),
    valeur TEXT NOT NULL CHECK (char_length(valeur) BETWEEN 1 AND 60),
    ordre INTEGER NOT NULL,
    CONSTRAINT pil_publication_ligne_fk FOREIGN KEY (etablissement_id, publication_id) REFERENCES public.pil_publication (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS pil_publication_ligne_idx ON public.pil_publication_ligne (etablissement_id, publication_id, ordre);

SELECT ent_rls_poser(ARRAY['pil_publication', 'pil_publication_ligne']);
