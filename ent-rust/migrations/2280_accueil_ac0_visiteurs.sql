-- Socle 14 (accueil, sorties et sûreté), lot AC0 « registre des visiteurs » — migration 2280 (plage 2280–2299 du socle 14).
-- Réf. : docs/socles/14_ACCUEIL_SURETE.md §4 et §6 (R-AC1 à R-AC8) ; livraison : docs/socles/14_ACCUEIL_SURETE_AC0_LIVRAISON.md.
--
-- Contenu :
--   1. `ent_accueil_visite` : une ligne par visite (arrivée, départ). Une visite ne se supprime jamais et ne se modifie que
--      par deux gestes uniques : l'enregistrement du départ, puis l'anonymisation au bout de 6 mois (nom, prénom et
--      organisme effacés ; motif, heures et badge restent pour les statistiques) ;
--   2. `ent_accueil_lecture` : journal des lectures du registre (ajout seul), car le registre porte des noms d'adultes.
--
-- Aucune donnée d'élève, aucune pièce d'identité conservée (R-AC2 : « pièce vue » est un oui / non, jamais un numéro),
-- aucune colonne JSON (D-036), aucun BYTEA (E5). Additive et rejouable (E8). Les relations sont qualifiées `public.`
-- (pas de `SET search_path` de session : il resterait posé sur la connexion du pool).

-- ───────────────────────── 1. Visites ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_accueil_visite (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    -- Identité du visiteur : NULL seulement après anonymisation (contrainte de cohérence plus bas).
    nom TEXT,
    prenom TEXT,
    organisme TEXT,
    motif TEXT NOT NULL,
    -- Personne ou service visité : au moins l'un des deux.
    visite_user_id UUID REFERENCES public.ent_user (id),
    service_visite TEXT,
    -- Numéro du badge visiteur remis (libre, court) ; le badge se récupère au départ.
    badge_numero TEXT,
    -- La pièce d'identité a-t-elle été vue ? Oui / non : jamais de numéro ni de copie (R-AC2).
    piece_verifiee BOOLEAN NOT NULL DEFAULT false,
    -- Personnes qui accompagnent le visiteur (comptées dans les adultes présents en cas d'alerte).
    nb_accompagnants SMALLINT NOT NULL DEFAULT 0,
    arrivee_le TIMESTAMPTZ NOT NULL,
    saisi_par UUID NOT NULL REFERENCES public.ent_user (id),
    depart_le TIMESTAMPTZ,
    depart_saisi_par UUID REFERENCES public.ent_user (id),
    anonymise_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_accueil_visite_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_accueil_visite_motif_chk CHECK (motif IN (
        'rendez_vous', 'parent', 'candidat_famille', 'livraison', 'prestataire', 'intervenant', 'inspection',
        'officiel', 'autre')),
    CONSTRAINT ent_accueil_visite_nom_chk CHECK (nom IS NULL OR char_length(btrim(nom)) BETWEEN 1 AND 100),
    CONSTRAINT ent_accueil_visite_prenom_chk CHECK (prenom IS NULL OR char_length(btrim(prenom)) BETWEEN 1 AND 100),
    CONSTRAINT ent_accueil_visite_organisme_chk CHECK (
        organisme IS NULL OR char_length(btrim(organisme)) BETWEEN 1 AND 120),
    CONSTRAINT ent_accueil_visite_service_chk CHECK (
        service_visite IS NULL OR char_length(btrim(service_visite)) BETWEEN 1 AND 80),
    CONSTRAINT ent_accueil_visite_visite_chk CHECK (visite_user_id IS NOT NULL OR service_visite IS NOT NULL),
    CONSTRAINT ent_accueil_visite_badge_chk CHECK (badge_numero IS NULL OR badge_numero ~ '^[A-Za-z0-9 -]{1,20}$'),
    CONSTRAINT ent_accueil_visite_accomp_chk CHECK (nb_accompagnants BETWEEN 0 AND 50),
    CONSTRAINT ent_accueil_visite_depart_chk CHECK (
        (depart_le IS NULL) = (depart_saisi_par IS NULL) AND (depart_le IS NULL OR depart_le >= arrivee_le)),
    -- Identité présente tant que la visite n'est pas anonymisée ; effacée en bloc ensuite.
    CONSTRAINT ent_accueil_visite_anonymise_chk CHECK (
        (anonymise_le IS NULL AND nom IS NOT NULL AND prenom IS NOT NULL)
        OR (anonymise_le IS NOT NULL AND nom IS NULL AND prenom IS NULL AND organisme IS NULL))
);
CREATE INDEX IF NOT EXISTS ent_accueil_visite_arrivee_idx
    ON public.ent_accueil_visite (etablissement_id, arrivee_le DESC);
CREATE INDEX IF NOT EXISTS ent_accueil_visite_sur_site_idx
    ON public.ent_accueil_visite (etablissement_id, arrivee_le DESC) WHERE depart_le IS NULL;
CREATE INDEX IF NOT EXISTS ent_accueil_visite_anonymiser_idx
    ON public.ent_accueil_visite (etablissement_id, arrivee_le) WHERE anonymise_le IS NULL;

-- ───────────────────────── 2. Journal des lectures ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_accueil_lecture (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    user_id UUID NOT NULL REFERENCES public.ent_user (id),
    objet TEXT NOT NULL CHECK (objet IN ('presents', 'registre')),
    a TIMESTAMPTZ NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS ent_accueil_lecture_idx ON public.ent_accueil_lecture (etablissement_id, a DESC);

-- ───────────────────────── 3. Gardes : ajout seul, deux transitions permises, TRUNCATE interdit ─────────────────────────
CREATE OR REPLACE FUNCTION public.ent_accueil_visite_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_accueil_visite : une visite ne se supprime pas (registre en ajout seul, R-AC3)'
            USING ERRCODE = '42501';
    END IF;
    -- Tout ce qui n'est pas le départ ou l'anonymisation est figé.
    IF (NEW.id, NEW.etablissement_id, NEW.motif, NEW.visite_user_id, NEW.service_visite, NEW.badge_numero,
        NEW.piece_verifiee, NEW.nb_accompagnants, NEW.arrivee_le, NEW.saisi_par, NEW.cree_le)
       IS DISTINCT FROM
       (OLD.id, OLD.etablissement_id, OLD.motif, OLD.visite_user_id, OLD.service_visite, OLD.badge_numero,
        OLD.piece_verifiee, OLD.nb_accompagnants, OLD.arrivee_le, OLD.saisi_par, OLD.cree_le) THEN
        RAISE EXCEPTION 'ent_accueil_visite : seuls le départ et l''anonymisation modifient une visite (R-AC3)'
            USING ERRCODE = '42501';
    END IF;
    -- Départ : une seule fois, sans toucher à l'identité.
    IF NEW.depart_le IS DISTINCT FROM OLD.depart_le OR NEW.depart_saisi_par IS DISTINCT FROM OLD.depart_saisi_par THEN
        IF OLD.depart_le IS NOT NULL THEN
            RAISE EXCEPTION 'ent_accueil_visite : le départ est déjà enregistré (R-AC3)' USING ERRCODE = '42501';
        END IF;
        IF (NEW.nom, NEW.prenom, NEW.organisme, NEW.anonymise_le)
           IS DISTINCT FROM (OLD.nom, OLD.prenom, OLD.organisme, OLD.anonymise_le) THEN
            RAISE EXCEPTION 'ent_accueil_visite : le départ ne touche pas à l''identité (R-AC3)' USING ERRCODE = '42501';
        END IF;
        RETURN NEW;
    END IF;
    -- Anonymisation : une seule fois, jamais de retour en arrière.
    IF NEW.anonymise_le IS DISTINCT FROM OLD.anonymise_le
       OR NEW.nom IS DISTINCT FROM OLD.nom OR NEW.prenom IS DISTINCT FROM OLD.prenom
       OR NEW.organisme IS DISTINCT FROM OLD.organisme THEN
        IF OLD.anonymise_le IS NOT NULL OR NEW.anonymise_le IS NULL THEN
            RAISE EXCEPTION 'ent_accueil_visite : l''anonymisation est définitive (R-AC3)' USING ERRCODE = '42501';
        END IF;
        RETURN NEW;
    END IF;
    RETURN NEW;
END
$$;

DROP TRIGGER IF EXISTS ent_accueil_visite_garde ON public.ent_accueil_visite;
CREATE TRIGGER ent_accueil_visite_garde BEFORE UPDATE OR DELETE ON public.ent_accueil_visite
    FOR EACH ROW EXECUTE FUNCTION public.ent_accueil_visite_garde();

CREATE OR REPLACE FUNCTION public.ent_accueil_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION '% : ajout seul (R-AC3)', TG_TABLE_NAME USING ERRCODE = '42501';
END
$$;

DROP TRIGGER IF EXISTS ent_accueil_lecture_ajout_seul ON public.ent_accueil_lecture;
CREATE TRIGGER ent_accueil_lecture_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_accueil_lecture
    FOR EACH ROW EXECUTE FUNCTION public.ent_accueil_ajout_seul();

DO $$
DECLARE
    t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_accueil_visite', 'ent_accueil_lecture']
    LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_sans_truncate', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE TRUNCATE ON public.%I FOR EACH STATEMENT '
                       'EXECUTE FUNCTION public.ent_accueil_ajout_seul()', t || '_sans_truncate', t);
    END LOOP;
END
$$;

SELECT public.ent_rls_poser(ARRAY['ent_accueil_visite', 'ent_accueil_lecture']);
