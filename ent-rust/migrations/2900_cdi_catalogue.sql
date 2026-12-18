-- 2900 — Socle 45 (CDI), lot BIB0–BIB1 : paramètres, autorités, sujets, séries, notices (`45_CDI.md` §8, §25).
-- Additive et rejouable. Règle 38 : en fin de tableau MIGRATIONS ; RLS par `ent_rls_poser`.
-- Les codes fermés (nature, niveau, adaptation, origine, rôle) sont des CHECK : la liste vit dans `domain-eleve::cdi`,
-- un test la compare à ces contraintes. Aucune colonne JSON ni tableau (D-036). Une notice ne se supprime pas (E6).

CREATE TABLE IF NOT EXISTS public.ent_cdi_parametres (
    etablissement_id       UUID PRIMARY KEY,
    actif                  BOOLEAN NOT NULL DEFAULT false,
    catalogue_public       BOOLEAN NOT NULL DEFAULT false,
    delai_deliement_jours  INTEGER NOT NULL DEFAULT 30,
    mode                   TEXT NOT NULL DEFAULT 'sigb',
    version                INTEGER NOT NULL DEFAULT 1,
    cree_le                TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le             TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_par            UUID,
    CONSTRAINT ent_cdi_parametres_mode_chk CHECK (mode IN ('sigb', 'passerelle')),
    -- R-CDI2 : le lien nominatif d'un prêt rendu est délié en 4 mois au plus.
    CONSTRAINT ent_cdi_parametres_deliement_chk CHECK (delai_deliement_jours BETWEEN 0 AND 120)
);

CREATE TABLE IF NOT EXISTS public.ent_cdi_autorite (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    nom               TEXT NOT NULL,
    prenom            TEXT,
    nom_normalise     TEXT NOT NULL,
    fusionnee_dans    UUID,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par          UUID,
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cdi_autorite_nom_chk CHECK (char_length(btrim(nom)) BETWEEN 1 AND 200),
    CONSTRAINT ent_cdi_autorite_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cdi_autorite_fusion_fkey FOREIGN KEY (etablissement_id, fusionnee_dans)
        REFERENCES public.ent_cdi_autorite (etablissement_id, id),
    CONSTRAINT ent_cdi_autorite_pas_soi_chk CHECK (fusionnee_dans IS NULL OR fusionnee_dans <> id)
);
CREATE INDEX IF NOT EXISTS ent_cdi_autorite_nom_idx ON public.ent_cdi_autorite (etablissement_id, nom_normalise);

CREATE TABLE IF NOT EXISTS public.ent_cdi_sujet (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    libelle           TEXT NOT NULL,
    libelle_normalise TEXT NOT NULL,
    parent_id         UUID,
    source            TEXT NOT NULL DEFAULT 'etablissement',
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par          UUID,
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cdi_sujet_libelle_chk CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 200),
    CONSTRAINT ent_cdi_sujet_source_chk CHECK (source IN ('etablissement', 'jeu_depart')),
    CONSTRAINT ent_cdi_sujet_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cdi_sujet_libelle_uniq UNIQUE (etablissement_id, libelle_normalise),
    CONSTRAINT ent_cdi_sujet_parent_fkey FOREIGN KEY (etablissement_id, parent_id)
        REFERENCES public.ent_cdi_sujet (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_cdi_serie (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    titre             TEXT NOT NULL,
    titre_normalise   TEXT NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par          UUID,
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cdi_serie_titre_chk CHECK (char_length(btrim(titre)) BETWEEN 1 AND 300),
    CONSTRAINT ent_cdi_serie_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cdi_serie_titre_uniq UNIQUE (etablissement_id, titre_normalise)
);

CREATE TABLE IF NOT EXISTS public.ent_cdi_notice (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    nature_code       TEXT NOT NULL,
    titre             TEXT NOT NULL,
    sous_titre        TEXT,
    titre_normalise   TEXT NOT NULL,
    serie_id          UUID,
    rang_serie        INTEGER,
    editeur           TEXT,
    collection        TEXT,
    annee             INTEGER,
    isbn13            TEXT,
    issn              TEXT,
    langue            TEXT NOT NULL DEFAULT 'fr',
    pages             INTEGER,
    niveau            TEXT NOT NULL DEFAULT 'tous',
    genre_code        TEXT,
    resume            TEXT,
    resume_origine    TEXT NOT NULL DEFAULT 'documentaliste',
    cote              TEXT,
    adaptation        TEXT NOT NULL DEFAULT 'aucune',
    avertissement     TEXT,
    lien_ressource    TEXT,
    origine           TEXT NOT NULL DEFAULT 'saisie',
    parent_notice_id  UUID,
    date_parution     DATE,
    etat              TEXT NOT NULL DEFAULT 'active',
    retiree_le        TIMESTAMPTZ,
    fusionnee_dans    UUID,
    version           INTEGER NOT NULL DEFAULT 1,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par          UUID,
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_par       UUID,
    CONSTRAINT ent_cdi_notice_nature_chk CHECK (nature_code IN (
        'livre', 'bd', 'manga', 'album', 'livre_audio', 'gros_caracteres', 'falc', 'periodique', 'numero', 'article',
        'dvd', 'cd', 'ressource_numerique', 'exposition', 'jeu', 'kit', 'manuel', 'document_orientation', 'travail_eleve')),
    CONSTRAINT ent_cdi_notice_titre_chk CHECK (char_length(btrim(titre)) BETWEEN 1 AND 500),
    CONSTRAINT ent_cdi_notice_niveau_chk CHECK (niveau IN ('cycle3', 'cycle4', 'lycee', 'adulte', 'tous')),
    CONSTRAINT ent_cdi_notice_adaptation_chk CHECK (adaptation IN ('aucune', 'gros_caracteres', 'audio', 'falc', 'daisy')),
    CONSTRAINT ent_cdi_notice_resume_origine_chk CHECK (resume_origine IN ('editeur', 'documentaliste', 'ia_valide')),
    CONSTRAINT ent_cdi_notice_origine_chk CHECK (origine IN ('saisie', 'import_bnf', 'import_sigb', 'ia_valide')),
    CONSTRAINT ent_cdi_notice_etat_chk CHECK (etat IN ('active', 'retiree')),
    CONSTRAINT ent_cdi_notice_isbn_chk CHECK (isbn13 IS NULL OR isbn13 ~ '^97[89][0-9]{10}$'),
    CONSTRAINT ent_cdi_notice_issn_chk CHECK (issn IS NULL OR issn ~ '^[0-9]{4}-[0-9]{3}[0-9X]$'),
    CONSTRAINT ent_cdi_notice_annee_chk CHECK (annee IS NULL OR annee BETWEEN 1400 AND 2200),
    CONSTRAINT ent_cdi_notice_pages_chk CHECK (pages IS NULL OR pages BETWEEN 1 AND 100000),
    CONSTRAINT ent_cdi_notice_rang_chk CHECK (rang_serie IS NULL OR (rang_serie BETWEEN 0 AND 10000 AND serie_id IS NOT NULL)),
    CONSTRAINT ent_cdi_notice_lien_chk CHECK (lien_ressource IS NULL OR lien_ressource ~ '^https://'),
    CONSTRAINT ent_cdi_notice_retiree_chk CHECK ((etat = 'retiree') = (retiree_le IS NOT NULL)),
    CONSTRAINT ent_cdi_notice_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cdi_notice_serie_fkey FOREIGN KEY (etablissement_id, serie_id)
        REFERENCES public.ent_cdi_serie (etablissement_id, id),
    CONSTRAINT ent_cdi_notice_parent_fkey FOREIGN KEY (etablissement_id, parent_notice_id)
        REFERENCES public.ent_cdi_notice (etablissement_id, id),
    CONSTRAINT ent_cdi_notice_fusion_fkey FOREIGN KEY (etablissement_id, fusionnee_dans)
        REFERENCES public.ent_cdi_notice (etablissement_id, id)
);
-- CCD-16 : un même ISBN ne décrit qu'une notice active ; une notice retirée libère l'ISBN.
CREATE UNIQUE INDEX IF NOT EXISTS ent_cdi_notice_isbn_uq
    ON public.ent_cdi_notice (etablissement_id, isbn13) WHERE isbn13 IS NOT NULL AND etat = 'active';
CREATE INDEX IF NOT EXISTS ent_cdi_notice_titre_idx ON public.ent_cdi_notice (etablissement_id, titre_normalise);
CREATE INDEX IF NOT EXISTS ent_cdi_notice_serie_idx ON public.ent_cdi_notice (etablissement_id, serie_id) WHERE serie_id IS NOT NULL;

CREATE TABLE IF NOT EXISTS public.ent_cdi_notice_auteur (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    notice_id         UUID NOT NULL,
    autorite_id       UUID NOT NULL,
    role_code         TEXT NOT NULL DEFAULT 'auteur',
    ordre             INTEGER NOT NULL DEFAULT 0,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cdi_notice_auteur_role_chk CHECK (role_code IN (
        'auteur', 'illustrateur', 'traducteur', 'scenariste', 'dessinateur', 'preface', 'directeur', 'interprete')),
    CONSTRAINT ent_cdi_notice_auteur_uniq UNIQUE (etablissement_id, notice_id, autorite_id, role_code),
    CONSTRAINT ent_cdi_notice_auteur_notice_fkey FOREIGN KEY (etablissement_id, notice_id)
        REFERENCES public.ent_cdi_notice (etablissement_id, id),
    CONSTRAINT ent_cdi_notice_auteur_autorite_fkey FOREIGN KEY (etablissement_id, autorite_id)
        REFERENCES public.ent_cdi_autorite (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_cdi_notice_sujet (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    notice_id         UUID NOT NULL,
    sujet_id          UUID NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cdi_notice_sujet_uniq UNIQUE (etablissement_id, notice_id, sujet_id),
    CONSTRAINT ent_cdi_notice_sujet_notice_fkey FOREIGN KEY (etablissement_id, notice_id)
        REFERENCES public.ent_cdi_notice (etablissement_id, id),
    CONSTRAINT ent_cdi_notice_sujet_sujet_fkey FOREIGN KEY (etablissement_id, sujet_id)
        REFERENCES public.ent_cdi_sujet (etablissement_id, id)
);

-- Une notice ne se supprime pas : on la retire (état daté). Les liens auteur/sujet se refont par l'application.
CREATE OR REPLACE FUNCTION public.ent_trg_cdi_notice_sans_suppression() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION 'CDI : une notice ne se supprime pas (la retirer)' USING ERRCODE = 'check_violation';
END
$$;
DROP TRIGGER IF EXISTS ent_cdi_notice_sans_suppression ON public.ent_cdi_notice;
CREATE TRIGGER ent_cdi_notice_sans_suppression
    BEFORE DELETE ON public.ent_cdi_notice
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cdi_notice_sans_suppression();

SELECT ent_rls_poser(ARRAY['ent_cdi_parametres', 'ent_cdi_autorite', 'ent_cdi_sujet', 'ent_cdi_serie', 'ent_cdi_notice',
                           'ent_cdi_notice_auteur', 'ent_cdi_notice_sujet']);
