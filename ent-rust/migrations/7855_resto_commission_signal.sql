-- Socle 40, R9 : remarques et propositions réunies pour la commission des menus (RES-241), et signal facultatif au CPE
-- quand un demi-pensionnaire présent en cours ne passe plus au self (RES-225, S-4014, désactivé par défaut).
CREATE TABLE IF NOT EXISTS public.ent_repas_remarque (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    jour DATE NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('plainte', 'proposition')),
    texte TEXT NOT NULL CHECK (length(btrim(texte)) BETWEEN 3 AND 500),
    suite TEXT CHECK (length(suite) <= 500),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS ent_repas_remarque_jour_idx ON public.ent_repas_remarque (etablissement_id, jour);

CREATE TABLE IF NOT EXISTS public.ent_repas_signal_reglage (
    etablissement_id UUID PRIMARY KEY,
    jours SMALLINT NOT NULL CHECK (jours BETWEEN 0 AND 15),
    maj_par UUID NOT NULL,
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

SELECT public.ent_rls_poser(ARRAY['ent_repas_remarque', 'ent_repas_signal_reglage']);
