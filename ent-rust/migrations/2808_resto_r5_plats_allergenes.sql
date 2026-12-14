-- 2808 — Socle 40, lot R5 (menus), première tranche : plats, les 14 allergènes à déclaration obligatoire, labels.
--
-- * `ent_repas_allergene` et `ent_repas_label` : référentiels globaux (règlement UE 1169/2011, annexe II), sans RLS ;
-- * `ent_repas_plat` : un plat réutilisable d'une semaine à l'autre ; ses 14 allergènes sont toujours présents en base
--   (`non_renseigne` par défaut) : « non renseigné » bloque la publication d'un menu (R-RS20) ;
-- * aucun jsonb, aucun tableau, aucune donnée sur une personne.
-- Additive. Règle 38 : en fin de tableau MIGRATIONS ; RLS par `ent_rls_poser` sur les tables d'établissement.

CREATE TABLE IF NOT EXISTS public.ent_repas_allergene (
    code     TEXT PRIMARY KEY,
    libelle  TEXT NOT NULL,
    rang     SMALLINT NOT NULL UNIQUE
);

INSERT INTO public.ent_repas_allergene (code, libelle, rang) VALUES
    ('gluten', 'Céréales contenant du gluten', 1),
    ('crustaces', 'Crustacés', 2),
    ('oeufs', 'Œufs', 3),
    ('poisson', 'Poissons', 4),
    ('arachides', 'Arachides', 5),
    ('soja', 'Soja', 6),
    ('lait', 'Lait', 7),
    ('fruits_a_coque', 'Fruits à coque', 8),
    ('celeri', 'Céleri', 9),
    ('moutarde', 'Moutarde', 10),
    ('sesame', 'Graines de sésame', 11),
    ('sulfites', 'Anhydride sulfureux et sulfites', 12),
    ('lupin', 'Lupin', 13),
    ('mollusques', 'Mollusques', 14)
ON CONFLICT (code) DO NOTHING;

CREATE TABLE IF NOT EXISTS public.ent_repas_label (
    code     TEXT PRIMARY KEY,
    libelle  TEXT NOT NULL
);

INSERT INTO public.ent_repas_label (code, libelle) VALUES
    ('bio', 'Agriculture biologique'),
    ('label_rouge', 'Label rouge'),
    ('aop', 'Appellation d''origine protégée'),
    ('igp', 'Indication géographique protégée'),
    ('peche_durable', 'Pêche durable'),
    ('fait_maison', 'Fait maison')
ON CONFLICT (code) DO NOTHING;

CREATE TABLE IF NOT EXISTS public.ent_repas_plat (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    libelle           TEXT NOT NULL,
    categorie         TEXT NOT NULL,
    vegetarien        BOOLEAN NOT NULL DEFAULT false,
    origine_viande    TEXT,
    de_saison         BOOLEAN NOT NULL DEFAULT false,
    actif             BOOLEAN NOT NULL DEFAULT true,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_repas_plat_libelle_chk CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 160),
    CONSTRAINT ent_repas_plat_categorie_chk CHECK (categorie IN
        ('entree', 'plat', 'accompagnement', 'laitage', 'dessert', 'autre')),
    CONSTRAINT ent_repas_plat_origine_chk CHECK (origine_viande IS NULL OR char_length(btrim(origine_viande)) BETWEEN 1 AND 80),
    CONSTRAINT ent_repas_plat_etab_id_uniq UNIQUE (etablissement_id, id)
);

CREATE INDEX IF NOT EXISTS ent_repas_plat_etab_idx ON public.ent_repas_plat (etablissement_id, actif, libelle);

CREATE TABLE IF NOT EXISTS public.ent_repas_plat_allergene (
    etablissement_id  UUID NOT NULL,
    plat_id           UUID NOT NULL,
    allergene_code    TEXT NOT NULL REFERENCES public.ent_repas_allergene (code),
    presence          TEXT NOT NULL DEFAULT 'non_renseigne',
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (plat_id, allergene_code),
    CONSTRAINT ent_repas_plat_allergene_presence_chk CHECK (presence IN ('present', 'traces', 'absent', 'non_renseigne')),
    CONSTRAINT ent_repas_plat_allergene_plat_fkey
        FOREIGN KEY (etablissement_id, plat_id) REFERENCES public.ent_repas_plat (etablissement_id, id)
);

CREATE INDEX IF NOT EXISTS ent_repas_plat_allergene_etab_idx
    ON public.ent_repas_plat_allergene (etablissement_id, plat_id);

CREATE TABLE IF NOT EXISTS public.ent_repas_plat_label (
    etablissement_id  UUID NOT NULL,
    plat_id           UUID NOT NULL,
    label_code        TEXT NOT NULL REFERENCES public.ent_repas_label (code),
    PRIMARY KEY (plat_id, label_code),
    CONSTRAINT ent_repas_plat_label_plat_fkey
        FOREIGN KEY (etablissement_id, plat_id) REFERENCES public.ent_repas_plat (etablissement_id, id)
);

SELECT ent_rls_poser(ARRAY['ent_repas_plat', 'ent_repas_plat_allergene', 'ent_repas_plat_label']);
