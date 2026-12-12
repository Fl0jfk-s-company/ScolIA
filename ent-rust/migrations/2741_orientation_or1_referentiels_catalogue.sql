-- 2741 — Socle 37 (orientation), lot OR1 : référentiel annuel de la fiche Avenir et catalogue des formations cibles.
-- Réf. : docs/socles/37_ORIENTATION.md §10.1, §19.1 (ORI-108, ORI-109, ORI-111), §23, RG-O13, R-OR13, R-OR15.
-- Additive et rejouable (E8). E1, E2, E6, E13 comme 2740 ; aucun JSON, tableau ni BYTEA.

-- Champs de la fiche Avenir de l'année (méthode de travail, autonomie… : liste chargée depuis le texte de l'année, jamais en dur).
CREATE TABLE IF NOT EXISTS public.ori_fiche_avenir_champ (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    code TEXT NOT NULL CHECK (code ~ '^[a-z][a-z0-9_]{1,39}$'),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120 AND libelle !~ '[\r\n]'),
    longueur_max SMALLINT NOT NULL CHECK (longueur_max BETWEEN 50 AND 4000),
    ordre SMALLINT NOT NULL DEFAULT 0 CHECK (ordre BETWEEN 0 AND 999),
    a_verifier BOOLEAN NOT NULL DEFAULT true,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ori_fiche_avenir_champ_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ori_fiche_avenir_champ_uq UNIQUE (etablissement_id, annee_id, code),
    CONSTRAINT ori_fiche_avenir_champ_annee_fk FOREIGN KEY (annee_id, etablissement_id)
        REFERENCES public.ent_annee_scolaire (id, etablissement_id) ON DELETE RESTRICT
);

-- Échelle de l'avis du chef d'établissement de l'année (libellés exacts [NV] : saisis depuis le texte de l'année).
CREATE TABLE IF NOT EXISTS public.ori_avis_chef_valeur (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    code TEXT NOT NULL CHECK (code ~ '^[a-z][a-z0-9_]{1,39}$'),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120 AND libelle !~ '[\r\n]'),
    rang SMALLINT NOT NULL CHECK (rang BETWEEN 1 AND 20),
    -- R-OR18 : un avis réservé ou défavorable est relu un à un.
    exige_relecture BOOLEAN NOT NULL DEFAULT false,
    a_verifier BOOLEAN NOT NULL DEFAULT true,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ori_avis_chef_valeur_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ori_avis_chef_valeur_uq UNIQUE (etablissement_id, annee_id, code),
    CONSTRAINT ori_avis_chef_valeur_rang_uq UNIQUE (etablissement_id, annee_id, rang),
    CONSTRAINT ori_avis_chef_valeur_annee_fk FOREIGN KEY (annee_id, etablissement_id)
        REFERENCES public.ent_annee_scolaire (id, etablissement_id) ON DELETE RESTRICT
);

-- Formations cibles (Affelnet, Parcoursup) : externes, ajout libre par le secrétariat ; le catalogue national n'est pas supposé
-- exhaustif. `destination_id` désignera une destination du circuit du 23 (`orn_destination`, lot B8) pour le contrôle de cohérence :
-- la table n'existe pas encore dans ENT, la clé étrangère sera posée avec le lot OR5.
CREATE TABLE IF NOT EXISTS public.ori_formation_cible (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 300 AND libelle !~ '[\r\n]'),
    code_bcn TEXT CHECK (code_bcn IS NULL OR code_bcn ~ '^[A-Za-z0-9]{1,20}$'),
    uai TEXT CHECK (uai IS NULL OR uai ~ '^[0-9]{7}[A-Z]$'),
    etablissement_libelle TEXT NOT NULL CHECK (char_length(btrim(etablissement_libelle)) BETWEEN 1 AND 200 AND etablissement_libelle !~ '[\r\n]'),
    commune TEXT CHECK (commune IS NULL OR (char_length(btrim(commune)) BETWEEN 1 AND 120 AND commune !~ '[\r\n]')),
    statut TEXT NOT NULL CHECK (statut IN ('public', 'prive_contrat', 'prive_hors_contrat', 'apprentissage', 'superieur', 'autre')),
    voie TEXT CHECK (voie IS NULL OR (char_length(btrim(voie)) BETWEEN 1 AND 80 AND voie !~ '[\r\n]')),
    destination_id UUID,
    recrutement_particulier BOOLEAN NOT NULL DEFAULT false,
    origine TEXT NOT NULL DEFAULT 'saisie' CHECK (origine IN ('saisie', 'import')),
    archive_le TIMESTAMPTZ,
    cree_par UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    CONSTRAINT ori_formation_cible_etab_id_uq UNIQUE (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ori_formation_cible_libelle_idx ON public.ori_formation_cible (etablissement_id, lower(libelle));
CREATE INDEX IF NOT EXISTS ori_formation_cible_uai_idx ON public.ori_formation_cible (etablissement_id, uai) WHERE uai IS NOT NULL;
-- Une même formation (libellé, UAI) ne s'ajoute pas deux fois tant qu'elle est active.
CREATE UNIQUE INDEX IF NOT EXISTS ori_formation_cible_doublon_uq
    ON public.ori_formation_cible (etablissement_id, lower(libelle), COALESCE(uai, '')) WHERE archive_le IS NULL;

DROP TRIGGER IF EXISTS ori_formation_cible_sans_suppression ON public.ori_formation_cible;
CREATE TRIGGER ori_formation_cible_sans_suppression BEFORE DELETE ON public.ori_formation_cible
    FOR EACH ROW EXECUTE FUNCTION public.ori_sans_suppression();

SELECT ent_rls_poser(ARRAY['ori_fiche_avenir_champ', 'ori_avis_chef_valeur', 'ori_formation_cible']);
