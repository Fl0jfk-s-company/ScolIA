-- 4000 — Socle 4 (dossier administratif), lot A3a : adresses structurées, foyers datés (`04_ADMINISTRATIF.md` §8.5, R-A5, ADM-20, 23, 24).
-- L'adresse est portée par le FOYER, pas par la personne : un déménagement est UNE écriture qui vaut pour tous les membres.
--   * `ent_adresse` : immuable (une correction ou un déménagement = une nouvelle ligne) ; aucune valeur dans les journaux ni les événements.
--   * `ent_foyer` : nature et fermeture ajoutées (l'existant, `libelle`, est conservé tel quel : les factures et les liens ne changent pas).
--   * `ent_foyer_membre` : une personne n'est membre que d'UN foyer à une date (exclusion gist).
--   * `ent_foyer_adresse` : une seule adresse par foyer et par usage à une date ; usage `lieu_de_vie` ou `domiciliation` (R-A5).
-- Reprise unique des liens existants : le foyer d'un lien devient le foyer de sa personne (un seul foyer par personne, le plus ancien).
-- Additive et rejouable. Aucune colonne JSON (D-036).
CREATE EXTENSION IF NOT EXISTS btree_gist;

CREATE TABLE IF NOT EXISTS public.ent_adresse (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    pays_cog TEXT NOT NULL DEFAULT '99100' CHECK (pays_cog ~ '^99[0-9]{3}$'),
    numero TEXT CHECK (numero IS NULL OR length(btrim(numero)) BETWEEN 1 AND 10),
    indice_repetition TEXT CHECK (indice_repetition IS NULL OR length(btrim(indice_repetition)) BETWEEN 1 AND 10),
    voie TEXT CHECK (voie IS NULL OR length(btrim(voie)) BETWEEN 1 AND 120),
    complement_1 TEXT CHECK (complement_1 IS NULL OR length(btrim(complement_1)) BETWEEN 1 AND 120),
    complement_2 TEXT CHECK (complement_2 IS NULL OR length(btrim(complement_2)) BETWEEN 1 AND 120),
    code_postal TEXT CHECK (code_postal IS NULL OR length(btrim(code_postal)) BETWEEN 1 AND 12),
    commune_cog TEXT CHECK (commune_cog IS NULL OR commune_cog ~ '^[0-9AB]{5}$'),
    commune_libelle TEXT CHECK (commune_libelle IS NULL OR length(btrim(commune_libelle)) BETWEEN 1 AND 80),
    lignes_libres TEXT[] CHECK (lignes_libres IS NULL OR cardinality(lignes_libres) BETWEEN 1 AND 6),
    normalisee TEXT NOT NULL DEFAULT 'non' CHECK (normalisee IN ('non', 'proposee', 'validee', 'forcee')),
    ban_id TEXT CHECK (ban_id IS NULL OR length(ban_id) <= 40),
    cree_par UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_adresse_etab_id_uq UNIQUE (etablissement_id, id),
    -- France : voie, code postal et commune ; étranger : des lignes libres.
    CONSTRAINT ent_adresse_forme_chk CHECK (
        (pays_cog = '99100' AND voie IS NOT NULL AND code_postal IS NOT NULL AND commune_libelle IS NOT NULL AND lignes_libres IS NULL)
        OR (pays_cog <> '99100' AND lignes_libres IS NOT NULL)
    ),
    -- Une adresse normalisée et validée a son code commune (listes mairie, tarifs par commune).
    CONSTRAINT ent_adresse_cog_chk CHECK (pays_cog <> '99100' OR normalisee NOT IN ('proposee', 'validee') OR commune_cog IS NOT NULL)
);

-- Immuable : aucune modification d'une adresse (la correction est une ligne nouvelle ; une adresse sans usage
-- reste en base jusqu'à la purge du lot A14).
CREATE OR REPLACE FUNCTION public.ent_trg_adresse_immuable() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION 'ent_adresse est immuable : une correction ou un déménagement crée une nouvelle adresse'
        USING ERRCODE = 'integrity_constraint_violation';
END;
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_adresse_immuable ON public.ent_adresse;
CREATE TRIGGER ent_adresse_immuable BEFORE UPDATE ON public.ent_adresse
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_adresse_immuable();

ALTER TABLE public.ent_foyer
    ADD COLUMN IF NOT EXISTS nature TEXT NOT NULL DEFAULT 'famille',
    ADD COLUMN IF NOT EXISTS ferme_le DATE;
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_foyer_nature_chk') THEN
        ALTER TABLE public.ent_foyer ADD CONSTRAINT ent_foyer_nature_chk CHECK (nature IN
            ('famille', 'personne_seule', 'accueil_ase', 'internat_tiers', 'organisme', 'sans_domicile_stable'));
    END IF;
END $$;
CREATE UNIQUE INDEX IF NOT EXISTS ent_foyer_etab_id_uq ON public.ent_foyer (etablissement_id, id);

CREATE TABLE IF NOT EXISTS public.ent_foyer_membre (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    foyer_id UUID NOT NULL,
    personne_id UUID NOT NULL,
    du DATE NOT NULL,
    au DATE,
    cree_par UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_foyer_membre_periode_chk CHECK (au IS NULL OR au >= du),
    CONSTRAINT ent_foyer_membre_foyer_fk FOREIGN KEY (etablissement_id, foyer_id)
        REFERENCES public.ent_foyer (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_foyer_membre_personne_fk FOREIGN KEY (etablissement_id, personne_id)
        REFERENCES public.ent_personne (etablissement_id, id) ON DELETE RESTRICT,
    -- Une personne n'est membre que d'UN foyer à une date.
    CONSTRAINT ent_foyer_membre_un_foyer_excl EXCLUDE USING gist (
        etablissement_id WITH =, personne_id WITH =, daterange(du, au, '[]') WITH &&)
);
CREATE INDEX IF NOT EXISTS ent_foyer_membre_foyer_idx ON public.ent_foyer_membre (etablissement_id, foyer_id) WHERE au IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_foyer_adresse (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    foyer_id UUID NOT NULL,
    adresse_id UUID NOT NULL,
    usage TEXT NOT NULL DEFAULT 'lieu_de_vie' CHECK (usage IN ('lieu_de_vie', 'domiciliation')),
    du DATE NOT NULL,
    au DATE,
    nature TEXT NOT NULL CHECK (nature IN ('demenagement', 'correction', 'creation', 'import')),
    cree_par UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_foyer_adresse_periode_chk CHECK (au IS NULL OR au >= du),
    CONSTRAINT ent_foyer_adresse_foyer_fk FOREIGN KEY (etablissement_id, foyer_id)
        REFERENCES public.ent_foyer (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_foyer_adresse_adresse_fk FOREIGN KEY (etablissement_id, adresse_id)
        REFERENCES public.ent_adresse (etablissement_id, id) ON DELETE RESTRICT,
    -- Une seule adresse par foyer, par usage et par date.
    CONSTRAINT ent_foyer_adresse_une_excl EXCLUDE USING gist (
        etablissement_id WITH =, foyer_id WITH =, usage WITH =, daterange(du, au, '[]') WITH &&)
);

-- Reprise unique : le foyer des liens existants devient le foyer de leur personne (le plus ancien, si plusieurs).
INSERT INTO public.ent_foyer_membre (id, etablissement_id, foyer_id, personne_id, du)
SELECT gen_random_uuid(), x.etablissement_id, x.foyer_id, x.personne_id, x.depuis
  FROM (
    SELECT DISTINCT ON (l.etablissement_id, l.personne_id)
           l.etablissement_id, l.foyer_id, l.personne_id, l.created_at::date AS depuis
      FROM public.ent_eleve_lien l
      JOIN public.ent_foyer f ON f.etablissement_id = l.etablissement_id AND f.id = l.foyer_id
     WHERE l.foyer_id IS NOT NULL AND l.personne_id IS NOT NULL
     ORDER BY l.etablissement_id, l.personne_id, l.created_at, l.id
  ) x
 WHERE NOT EXISTS (SELECT 1 FROM public.ent_foyer_membre m WHERE m.etablissement_id = x.etablissement_id AND m.personne_id = x.personne_id);

SELECT ent_rls_poser(ARRAY['ent_adresse', 'ent_foyer_membre', 'ent_foyer_adresse']);
