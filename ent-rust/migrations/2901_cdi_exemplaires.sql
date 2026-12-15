-- 2901 — Socle 45 (CDI), lot BIB1 : localisations, compteur de codes-barres, exemplaires (moteur commun au CDI, aux
-- manuels et au matériel du socle 44, Q-CDI2) et leurs faits en ajout seul (`45_CDI.md` §9, §25).
-- Additive et rejouable. Règle 38 : en fin de tableau MIGRATIONS ; RLS par `ent_rls_poser`.

CREATE TABLE IF NOT EXISTS public.ent_cdi_localisation (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    libelle           TEXT NOT NULL,
    libelle_normalise TEXT NOT NULL,
    site_id           UUID,
    salle_id          UUID,
    actif             BOOLEAN NOT NULL DEFAULT true,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par          UUID,
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cdi_localisation_libelle_chk CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120),
    CONSTRAINT ent_cdi_localisation_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cdi_localisation_libelle_uniq UNIQUE (etablissement_id, libelle_normalise)
);

-- Compteur par établissement : un numéro ne se réutilise jamais (même après retrait de l'exemplaire).
CREATE TABLE IF NOT EXISTS public.ent_cdi_compteur (
    etablissement_id  UUID PRIMARY KEY,
    dernier_numero    BIGINT NOT NULL DEFAULT 0,
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cdi_compteur_chk CHECK (dernier_numero BETWEEN 0 AND 99999999)
);

CREATE TABLE IF NOT EXISTS public.ent_exemplaire (
    id                  UUID PRIMARY KEY,
    etablissement_id    UUID NOT NULL,
    domaine             TEXT NOT NULL DEFAULT 'cdi',
    notice_id           UUID,
    code_barres         TEXT NOT NULL,
    cote                TEXT,
    localisation_id     UUID NOT NULL,
    etat                TEXT NOT NULL DEFAULT 'bon',
    statut              TEXT NOT NULL DEFAULT 'disponible',
    acquisition_mode    TEXT NOT NULL DEFAULT 'achat',
    acquis_le           DATE,
    prix_centimes       BIGINT,
    retire_le           TIMESTAMPTZ,
    retrait_motif       TEXT,
    retrait_devenir     TEXT,
    version             INTEGER NOT NULL DEFAULT 1,
    cree_le             TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par            UUID,
    modifie_le          TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_par         UUID,
    CONSTRAINT ent_exemplaire_domaine_chk CHECK (domaine IN ('cdi', 'manuel', 'materiel_44')),
    CONSTRAINT ent_exemplaire_etat_chk CHECK (etat IN ('neuf', 'bon', 'use', 'abime', 'hors_service')),
    CONSTRAINT ent_exemplaire_statut_chk CHECK (statut IN (
        'disponible', 'en_pret', 'reserve', 'exclu_pret', 'en_reparation', 'perdu', 'retire')),
    CONSTRAINT ent_exemplaire_acquisition_chk CHECK (acquisition_mode IN ('achat', 'don', 'specimen', 'abonnement', 'transfert')),
    CONSTRAINT ent_exemplaire_devenir_chk CHECK (retrait_devenir IS NULL OR retrait_devenir IN ('pilon', 'don', 'vente', 'transfert', 'archive')),
    CONSTRAINT ent_exemplaire_prix_chk CHECK (prix_centimes IS NULL OR prix_centimes >= 0),
    CONSTRAINT ent_exemplaire_code_chk CHECK (char_length(code_barres) BETWEEN 3 AND 40),
    CONSTRAINT ent_exemplaire_notice_chk CHECK (domaine <> 'cdi' OR notice_id IS NOT NULL),
    CONSTRAINT ent_exemplaire_retrait_chk CHECK (
        (statut = 'retire') = (retire_le IS NOT NULL) AND (statut = 'retire') = (retrait_devenir IS NOT NULL)),
    CONSTRAINT ent_exemplaire_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exemplaire_code_uniq UNIQUE (etablissement_id, code_barres),
    CONSTRAINT ent_exemplaire_notice_fkey FOREIGN KEY (etablissement_id, notice_id)
        REFERENCES public.ent_cdi_notice (etablissement_id, id),
    CONSTRAINT ent_exemplaire_localisation_fkey FOREIGN KEY (etablissement_id, localisation_id)
        REFERENCES public.ent_cdi_localisation (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_exemplaire_notice_idx ON public.ent_exemplaire (etablissement_id, notice_id) WHERE notice_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS ent_exemplaire_statut_idx ON public.ent_exemplaire (etablissement_id, statut);

-- Faits d'un exemplaire : journal en ajout seul (instantanés textuels avant/après, pas du JSON relu).
CREATE TABLE IF NOT EXISTS public.ent_exemplaire_fait (
    id                  UUID PRIMARY KEY,
    etablissement_id    UUID NOT NULL,
    exemplaire_id       UUID NOT NULL,
    a                   TIMESTAMPTZ NOT NULL DEFAULT now(),
    type                TEXT NOT NULL,
    avant               TEXT,
    apres               TEXT,
    acteur_user_id      UUID,
    motif               TEXT,
    cree_le             TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exemplaire_fait_type_chk CHECK (type IN (
        'creation', 'localisation', 'etat', 'statut', 'cote', 'retrait', 'reintegration')),
    CONSTRAINT ent_exemplaire_fait_exemplaire_fkey FOREIGN KEY (etablissement_id, exemplaire_id)
        REFERENCES public.ent_exemplaire (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_exemplaire_fait_idx ON public.ent_exemplaire_fait (etablissement_id, exemplaire_id, a);

CREATE OR REPLACE FUNCTION public.ent_trg_cdi_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION 'CDI : % en ajout seul (aucune modification ni suppression)', TG_TABLE_NAME USING ERRCODE = 'check_violation';
END
$$;
DROP TRIGGER IF EXISTS ent_exemplaire_fait_ajout_seul ON public.ent_exemplaire_fait;
CREATE TRIGGER ent_exemplaire_fait_ajout_seul
    BEFORE UPDATE OR DELETE ON public.ent_exemplaire_fait
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cdi_ajout_seul();

-- Un exemplaire ne se supprime pas ; un exemplaire retiré ne se modifie plus (sauf réintégration explicite, qui
-- remet le statut et vide les trois colonnes de retrait dans la même écriture).
CREATE OR REPLACE FUNCTION public.ent_trg_cdi_exemplaire_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'CDI : un exemplaire ne se supprime pas (le retirer de l''inventaire)' USING ERRCODE = 'check_violation';
    END IF;
    IF (NEW.id, NEW.etablissement_id, NEW.domaine, NEW.code_barres, NEW.cree_le)
       IS DISTINCT FROM (OLD.id, OLD.etablissement_id, OLD.domaine, OLD.code_barres, OLD.cree_le) THEN
        RAISE EXCEPTION 'CDI : identité, domaine et code-barres d''un exemplaire sont figés' USING ERRCODE = 'check_violation';
    END IF;
    IF OLD.statut = 'retire' AND NEW.statut <> 'disponible' THEN
        RAISE EXCEPTION 'CDI : un exemplaire retiré ne se modifie plus' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END
$$;
DROP TRIGGER IF EXISTS ent_exemplaire_garde ON public.ent_exemplaire;
CREATE TRIGGER ent_exemplaire_garde
    BEFORE UPDATE OR DELETE ON public.ent_exemplaire
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cdi_exemplaire_garde();

SELECT ent_rls_poser(ARRAY['ent_cdi_localisation', 'ent_cdi_compteur', 'ent_exemplaire', 'ent_exemplaire_fait']);
