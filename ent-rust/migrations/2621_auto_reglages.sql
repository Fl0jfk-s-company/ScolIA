-- Socle 31, lot AU2 : réglages des automatismes intégrés par l'établissement. Le catalogue (codes, bornes, défauts,
-- caractère obligatoire) est dans le code ; la base ne garde que les choix. Aucun JSON, aucun tableau.

CREATE TABLE IF NOT EXISTS public.ent_auto_reglage (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    automatisme_code TEXT NOT NULL CHECK (automatisme_code ~ '^[a-z][a-z0-9_.]{2,63}$'),
    actif BOOLEAN NOT NULL DEFAULT true,
    modifie_par UUID NOT NULL,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_auto_reglage_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_auto_reglage_code_uq UNIQUE (etablissement_id, automatisme_code)
);

CREATE TABLE IF NOT EXISTS public.ent_auto_reglage_param (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    reglage_id UUID NOT NULL,
    param_code TEXT NOT NULL CHECK (param_code ~ '^[a-z][a-z0-9_]{1,40}$'),
    type TEXT NOT NULL CHECK (type IN ('entier', 'duree_minutes', 'booleen')),
    valeur_entier INTEGER,
    valeur_booleen BOOLEAN,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_auto_reglage_param_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_auto_reglage_param_code_uq UNIQUE (etablissement_id, reglage_id, param_code),
    CONSTRAINT ent_auto_reglage_param_reglage_fk FOREIGN KEY (etablissement_id, reglage_id)
        REFERENCES public.ent_auto_reglage (etablissement_id, id),
    CONSTRAINT ent_auto_reglage_param_valeur_chk CHECK (
        (type = 'booleen' AND valeur_booleen IS NOT NULL AND valeur_entier IS NULL)
        OR (type IN ('entier', 'duree_minutes') AND valeur_entier IS NOT NULL AND valeur_booleen IS NULL))
);

SELECT public.ent_rls_poser(ARRAY['ent_auto_reglage', 'ent_auto_reglage_param']);
