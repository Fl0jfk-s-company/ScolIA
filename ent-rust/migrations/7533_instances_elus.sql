-- 7533 — Socle 46, lots DEM7 (espace élu et communication) et DEM13 (conservation)
-- (`46_INSTANCES.md` §5.8, §12, §14, §17.3, §20.7, §20.11 ; R-IVD12 corrigée en §31, R-IVD13, R-IVD23). Additive.
--
-- * associations de parents et leurs représentants ; consentement exprès de chaque parent, par association, en ajout seul
--   (la dernière ligne fait foi : accord ou retrait) ; chaque export de la liste communicable est journalisé ;
-- * durées de conservation des données d'élection réglées par l'établissement ; purge tracée des listes électorales,
--   émargements et réclamations, jamais des résultats ni des procès-verbaux.

CREATE TABLE IF NOT EXISTS public.ent_asso_parents (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    nom              TEXT NOT NULL CHECK (char_length(btrim(nom)) BETWEEN 1 AND 120 AND nom !~ '[\r\n]'),
    presentation     TEXT CHECK (presentation IS NULL OR char_length(presentation) <= 1000),
    contact_public   TEXT CHECK (contact_public IS NULL OR (char_length(contact_public) <= 200 AND contact_public !~ '[\r\n]')),
    cree_par         UUID NOT NULL,
    cree_le          TIMESTAMPTZ NOT NULL DEFAULT now(),
    retiree_le       TIMESTAMPTZ,
    retiree_par      UUID,
    CONSTRAINT ent_asso_parents_etab_id_uq UNIQUE (etablissement_id, id)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_asso_parents_nom_uq
    ON public.ent_asso_parents (etablissement_id, lower(btrim(nom))) WHERE retiree_le IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_asso_representant (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    association_id   UUID NOT NULL,
    personne_id      UUID NOT NULL,
    qualite          TEXT NOT NULL CHECK (char_length(btrim(qualite)) BETWEEN 1 AND 80 AND qualite !~ '[\r\n]'),
    cree_par         UUID NOT NULL,
    cree_le          TIMESTAMPTZ NOT NULL DEFAULT now(),
    fin_le           TIMESTAMPTZ,
    fin_par          UUID,
    CONSTRAINT ent_asso_representant_asso_fk FOREIGN KEY (etablissement_id, association_id)
        REFERENCES public.ent_asso_parents (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_asso_representant_personne_fk FOREIGN KEY (etablissement_id, personne_id)
        REFERENCES public.ent_personne (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_asso_representant_uq
    ON public.ent_asso_representant (etablissement_id, association_id, personne_id) WHERE fin_le IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_asso_consentement (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    association_id   UUID NOT NULL,
    personne_id      UUID NOT NULL,
    accorde          BOOLEAN NOT NULL,
    donne_par        UUID NOT NULL,
    cree_le          TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
    CONSTRAINT ent_asso_consentement_asso_fk FOREIGN KEY (etablissement_id, association_id)
        REFERENCES public.ent_asso_parents (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_asso_consentement_personne_fk FOREIGN KEY (etablissement_id, personne_id)
        REFERENCES public.ent_personne (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_asso_consentement_idx
    ON public.ent_asso_consentement (etablissement_id, association_id, personne_id, cree_le DESC);

CREATE TABLE IF NOT EXISTS public.ent_asso_export (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    association_id   UUID NOT NULL,
    exporte_par      UUID NOT NULL,
    nombre           INTEGER NOT NULL CHECK (nombre >= 0),
    empreinte        TEXT NOT NULL,
    cree_le          TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_asso_export_asso_fk FOREIGN KEY (etablissement_id, association_id)
        REFERENCES public.ent_asso_parents (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_election_conservation (
    etablissement_id UUID NOT NULL,
    categorie        TEXT NOT NULL CHECK (categorie IN ('parents', 'personnels_enseignement', 'personnels_atss',
                         'eleves_classes', 'membres_instance', 'libre')),
    duree_mois       SMALLINT NOT NULL CHECK (duree_mois BETWEEN 3 AND 120),
    modifie_par      UUID NOT NULL,
    modifie_le       TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, categorie)
);

CREATE TABLE IF NOT EXISTS public.ent_election_purge (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    election_id      UUID NOT NULL,
    purge_par        UUID NOT NULL,
    electeurs        INTEGER NOT NULL CHECK (electeurs >= 0),
    emargements      INTEGER NOT NULL CHECK (emargements >= 0),
    reclamations     INTEGER NOT NULL CHECK (reclamations >= 0),
    duree_mois       SMALLINT NOT NULL,
    visa_ref         TEXT CHECK (visa_ref IS NULL OR char_length(visa_ref) <= 120),
    cree_le          TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_election_purge_uq UNIQUE (etablissement_id, election_id),
    CONSTRAINT ent_election_purge_election_fk FOREIGN KEY (etablissement_id, election_id)
        REFERENCES public.ent_election (etablissement_id, id) ON DELETE RESTRICT
);

-- Consentements, exports et purges : ajout seul.
CREATE OR REPLACE FUNCTION public.ent_elus_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF current_setting('ent.purge_etablissement', true) = 'on' THEN
        IF TG_OP = 'DELETE' THEN
            RETURN OLD;
        END IF;
        RETURN NEW;
    END IF;
    RAISE EXCEPTION '% : ajout seul (46, §14)', TG_TABLE_NAME USING ERRCODE = '42501';
END;
$$;
DO $$
DECLARE t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_asso_consentement', 'ent_asso_export', 'ent_election_purge'] LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_garde', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE UPDATE OR DELETE ON public.%I FOR EACH ROW EXECUTE FUNCTION public.ent_elus_ajout_seul()', t || '_garde', t);
    END LOOP;
END $$;

-- La garde des élections (7530) reste ; une seule ouverture : la suppression d'un émargement d'une élection dont la
-- purge vient d'être tracée, dans la transaction qui l'a désignée.
CREATE OR REPLACE FUNCTION public.ent_election_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    -- Purge volontaire d'un établissement entier (jamais posée par l'application).
    IF TG_OP = 'DELETE' AND current_setting('ent.purge_etablissement', true) = 'on' THEN
        RETURN OLD;
    END IF;
    IF TG_TABLE_NAME = 'ent_election' THEN
        IF TG_OP = 'DELETE' THEN
            RAISE EXCEPTION 'une élection ne se supprime pas (46, §9)' USING ERRCODE = '42501';
        END IF;
        IF OLD.etat = 'annulee' THEN
            RAISE EXCEPTION 'élection annulée : elle ne change plus (46, §9)' USING ERRCODE = '42501';
        END IF;
        IF OLD.empreinte IS NOT NULL AND NEW.empreinte IS DISTINCT FROM OLD.empreinte THEN
            RAISE EXCEPTION 'la liste électorale figée ne se refige pas (R-IVD5)' USING ERRCODE = '42501';
        END IF;
        RETURN NEW;
    END IF;
    IF TG_TABLE_NAME = 'ent_election_emargement' AND TG_OP = 'DELETE' THEN
        IF current_setting('ent.purge_election', true) = OLD.election_id::text
           AND EXISTS (SELECT 1 FROM public.ent_election_purge p
                        WHERE p.etablissement_id = OLD.etablissement_id AND p.election_id = OLD.election_id) THEN
            RETURN OLD;
        END IF;
    END IF;
    RAISE EXCEPTION '% : ajout seul (46, §9)', TG_TABLE_NAME USING ERRCODE = '42501';
END;
$$;

SELECT ent_rls_poser(ARRAY['ent_asso_parents', 'ent_asso_representant', 'ent_asso_consentement', 'ent_asso_export',
                           'ent_election_conservation', 'ent_election_purge']);
