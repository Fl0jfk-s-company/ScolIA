-- 7482 — Socle 44, lot RM5 (conception 44 §14) : clés (organigramme, trousseaux, remises, pertes) et casiers.
-- * Une clé est un bien (`ent_materiel_bien`, catégorie `cle`) ; sa remise est un prêt (`ent_materiel_pret`) : un seul
--   détenteur à la fois, « clés à rendre » visible avec les autres prêts. Ces tables ne portent que ce qui est propre
--   aux clés. Aucun code de casier n'est jamais stocké (R-RM23). Aucun montant, aucune facturation.
-- Additive et rejouable. RLS posée.

CREATE TABLE IF NOT EXISTS public.ent_materiel_cles_reglage (
    etablissement_id UUID PRIMARY KEY CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    passe_general_direction BOOLEAN NOT NULL DEFAULT true,
    casiers_un_par_personne BOOLEAN NOT NULL DEFAULT true,
    casiers_vie_scolaire BOOLEAN NOT NULL DEFAULT true,
    retour_mois SMALLINT NOT NULL DEFAULT 8 CHECK (retour_mois BETWEEN 1 AND 12),
    modifie_par UUID NOT NULL,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS public.ent_materiel_cles_cle (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    bien_id UUID NOT NULL,
    type_cle TEXT NOT NULL CHECK (type_cle IN ('passe_general', 'passe_partiel', 'salle', 'autre')),
    PRIMARY KEY (etablissement_id, bien_id),
    CONSTRAINT ent_materiel_cles_cle_bien_fk FOREIGN KEY (etablissement_id, bien_id)
        REFERENCES public.ent_materiel_bien (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_materiel_cles_serrure (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    code TEXT NOT NULL CHECK (char_length(code) BETWEEN 1 AND 40),
    libelle TEXT NOT NULL CHECK (char_length(libelle) BETWEEN 1 AND 120),
    salle_id UUID REFERENCES public.ent_salle (id) ON DELETE RESTRICT,
    CONSTRAINT ent_materiel_cles_serrure_code_uq UNIQUE (etablissement_id, code),
    CONSTRAINT ent_materiel_cles_serrure_id_uq UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_materiel_cles_ouvre (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    bien_id UUID NOT NULL,
    serrure_id UUID NOT NULL,
    PRIMARY KEY (etablissement_id, bien_id, serrure_id),
    CONSTRAINT ent_materiel_cles_ouvre_cle_fk FOREIGN KEY (etablissement_id, bien_id)
        REFERENCES public.ent_materiel_cles_cle (etablissement_id, bien_id) ON DELETE CASCADE,
    CONSTRAINT ent_materiel_cles_ouvre_serrure_fk FOREIGN KEY (etablissement_id, serrure_id)
        REFERENCES public.ent_materiel_cles_serrure (etablissement_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS public.ent_materiel_cles_trousseau (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    code TEXT NOT NULL CHECK (char_length(code) BETWEEN 1 AND 40),
    libelle TEXT NOT NULL CHECK (char_length(libelle) BETWEEN 1 AND 120),
    CONSTRAINT ent_materiel_cles_trousseau_code_uq UNIQUE (etablissement_id, code),
    CONSTRAINT ent_materiel_cles_trousseau_id_uq UNIQUE (etablissement_id, id)
);

-- Une clé appartient à un trousseau au plus.
CREATE TABLE IF NOT EXISTS public.ent_materiel_cles_trousseau_cle (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    bien_id UUID NOT NULL,
    trousseau_id UUID NOT NULL,
    PRIMARY KEY (etablissement_id, bien_id),
    CONSTRAINT ent_materiel_cles_tc_cle_fk FOREIGN KEY (etablissement_id, bien_id)
        REFERENCES public.ent_materiel_cles_cle (etablissement_id, bien_id) ON DELETE CASCADE,
    CONSTRAINT ent_materiel_cles_tc_trousseau_fk FOREIGN KEY (etablissement_id, trousseau_id)
        REFERENCES public.ent_materiel_cles_trousseau (etablissement_id, id) ON DELETE CASCADE
);

-- Ce qui est propre à la remise d'une clé, en plus du prêt.
CREATE TABLE IF NOT EXISTS public.ent_materiel_cles_remise (
    pret_id UUID PRIMARY KEY REFERENCES public.ent_materiel_pret (id) ON DELETE RESTRICT,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    -- Intervenant ou prestataire sans compte : le prêt reste au nom de l'agent responsable.
    detenteur_externe TEXT CHECK (detenteur_externe IS NULL OR char_length(detenteur_externe) BETWEEN 1 AND 120),
    signee_papier BOOLEAN NOT NULL DEFAULT false,
    recue_le TIMESTAMPTZ
);

CREATE TABLE IF NOT EXISTS public.ent_materiel_cles_perte (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    bien_id UUID NOT NULL,
    pret_id UUID,
    declaree_par UUID NOT NULL,
    declaree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    circonstances TEXT CHECK (circonstances IS NULL OR char_length(circonstances) <= 500),
    decision TEXT NOT NULL DEFAULT 'a_decider' CHECK (decision IN ('a_decider', 'changer_serrures', 'sans_suite')),
    decide_par UUID,
    decide_le TIMESTAMPTZ,
    intervention_id UUID,
    CONSTRAINT ent_materiel_cles_perte_cle_fk FOREIGN KEY (etablissement_id, bien_id)
        REFERENCES public.ent_materiel_cles_cle (etablissement_id, bien_id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_materiel_cles_casier (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    numero TEXT NOT NULL CHECK (char_length(numero) BETWEEN 1 AND 30),
    lieu_libelle TEXT CHECK (lieu_libelle IS NULL OR char_length(lieu_libelle) <= 120),
    public TEXT NOT NULL CHECK (public IN ('eleve', 'personnel')),
    fermeture TEXT NOT NULL CHECK (fermeture IN ('cle', 'code', 'cadenas')),
    etat TEXT NOT NULL DEFAULT 'actif' CHECK (etat IN ('actif', 'hors_service')),
    code_a_changer BOOLEAN NOT NULL DEFAULT false,
    version INTEGER NOT NULL DEFAULT 1,
    CONSTRAINT ent_materiel_cles_casier_numero_uq UNIQUE (etablissement_id, numero),
    CONSTRAINT ent_materiel_cles_casier_id_uq UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_materiel_cles_attribution (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    casier_id UUID NOT NULL,
    eleve_id UUID,
    user_id UUID,
    du DATE NOT NULL,
    au DATE,
    constat_entree TEXT CHECK (constat_entree IS NULL OR constat_entree IN ('bon', 'abime', 'degrade')),
    observation_entree TEXT CHECK (observation_entree IS NULL OR char_length(observation_entree) <= 500),
    constat_sortie TEXT CHECK (constat_sortie IS NULL OR constat_sortie IN ('bon', 'abime', 'degrade')),
    observation_sortie TEXT CHECK (observation_sortie IS NULL OR char_length(observation_sortie) <= 500),
    attribue_par UUID NOT NULL,
    libere_par UUID,
    CONSTRAINT ent_materiel_cles_attr_occupant_chk CHECK ((eleve_id IS NULL) <> (user_id IS NULL)),
    CONSTRAINT ent_materiel_cles_attr_dates_chk CHECK (au IS NULL OR au >= du),
    CONSTRAINT ent_materiel_cles_attr_casier_fk FOREIGN KEY (etablissement_id, casier_id)
        REFERENCES public.ent_materiel_cles_casier (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_materiel_cles_attr_ouverte_uq
    ON public.ent_materiel_cles_attribution (etablissement_id, casier_id) WHERE au IS NULL;
CREATE INDEX IF NOT EXISTS ent_materiel_cles_attr_eleve_idx
    ON public.ent_materiel_cles_attribution (etablissement_id, eleve_id) WHERE eleve_id IS NOT NULL;

SELECT ent_rls_poser(ARRAY['ent_materiel_cles_reglage', 'ent_materiel_cles_cle', 'ent_materiel_cles_serrure',
    'ent_materiel_cles_ouvre', 'ent_materiel_cles_trousseau', 'ent_materiel_cles_trousseau_cle',
    'ent_materiel_cles_remise', 'ent_materiel_cles_perte', 'ent_materiel_cles_casier', 'ent_materiel_cles_attribution']);
