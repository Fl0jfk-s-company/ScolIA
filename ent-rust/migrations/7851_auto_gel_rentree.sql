-- Socle 31, AU5 (S-3105) : pendant la semaine de rentrée, les règles d'assiduité n'agissent pas (les emplois du temps et
-- les listes bougent). Sans ligne : 7 jours à compter du début de l'année ; 0 désactive.
CREATE TABLE IF NOT EXISTS public.ent_auto_gel_rentree (
    etablissement_id UUID PRIMARY KEY,
    jours SMALLINT NOT NULL CHECK (jours BETWEEN 0 AND 31),
    maj_par UUID NOT NULL,
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
SELECT public.ent_rls_poser(ARRAY['ent_auto_gel_rentree']);
