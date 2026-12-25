-- 2921 — Socle 46, lot DEM0 : instances, sièges, mandats (`46_INSTANCES.md` §8, §22).
--
-- * une instance est un organe d'un type du référentiel (2920) ou une instance libre (sans règle réglementaire), pour
--   une année scolaire ;
-- * un siège a une qualité (titulaire / suppléant), une voix, un collège du type ; un suppléant pointe son titulaire ;
-- * un mandat est une personne (`ent_personne`) qui siège sur un siège pendant une période. Deux mandats ne se chevauchent
--   jamais sur un même siège (contrainte d'exclusion). Un mandat ne s'efface pas et ne se réécrit pas : il se CLÔT
--   (date, motif, auteur), une seule fois ; un remplacement clôt l'ancien et ouvre le nouveau.
-- Un mandat d'élu exige sa pièce (PV papier, saisie manuelle) ou son scrutin (lots DEM1 à DEM4). Additive.
-- Règle 38 : fin de tableau MIGRATIONS ; fonctions avec `search_path` ; RLS par `ent_rls_poser`.

CREATE EXTENSION IF NOT EXISTS btree_gist;

CREATE TABLE IF NOT EXISTS public.ent_instance (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    type_id           UUID REFERENCES public.ref_instance_type (id),
    libelle           TEXT NOT NULL,
    annee_id          UUID NOT NULL,
    du                DATE NOT NULL,
    au                DATE,
    etat              TEXT NOT NULL DEFAULT 'active',
    cree_par          UUID NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le        TIMESTAMPTZ NOT NULL DEFAULT now(),
    version           INTEGER NOT NULL DEFAULT 1,
    CONSTRAINT ent_instance_libelle_chk CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 160 AND libelle !~ '[\r\n]'),
    CONSTRAINT ent_instance_etat_chk CHECK (etat IN ('preparation', 'active', 'close')),
    CONSTRAINT ent_instance_dates_chk CHECK (au IS NULL OR au >= du),
    CONSTRAINT ent_instance_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_instance_annee_libelle_uq UNIQUE (etablissement_id, annee_id, libelle),
    CONSTRAINT ent_instance_annee_fk FOREIGN KEY (etablissement_id, annee_id)
        REFERENCES public.ent_annee_scolaire (etablissement_id, id) ON DELETE RESTRICT
);
-- Un seul CA (ou CVL…) par année et par établissement : une instance de type réglementaire n'a qu'un exemplaire.
CREATE UNIQUE INDEX IF NOT EXISTS ent_instance_type_annee_uq
    ON public.ent_instance (etablissement_id, annee_id, type_id) WHERE type_id IS NOT NULL;

CREATE TABLE IF NOT EXISTS public.ent_instance_siege (
    id                  UUID PRIMARY KEY,
    etablissement_id    UUID NOT NULL,
    instance_id         UUID NOT NULL,
    college_code        TEXT,
    rang                INTEGER NOT NULL CHECK (rang BETWEEN 1 AND 200),
    qualite             TEXT NOT NULL,
    voix                TEXT NOT NULL,
    titulaire_siege_id  UUID,
    libelle             TEXT,
    cree_le             TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_instance_siege_qualite_chk CHECK (qualite IN ('titulaire', 'suppleant')),
    CONSTRAINT ent_instance_siege_voix_chk CHECK (voix IN ('deliberative', 'consultative')),
    CONSTRAINT ent_instance_siege_libelle_chk CHECK (libelle IS NULL OR (char_length(btrim(libelle)) BETWEEN 1 AND 120 AND libelle !~ '[\r\n]')),
    CONSTRAINT ent_instance_siege_suppleant_chk CHECK ((qualite = 'suppleant') = (titulaire_siege_id IS NOT NULL)),
    CONSTRAINT ent_instance_siege_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_instance_siege_rang_uq UNIQUE (etablissement_id, instance_id, college_code, qualite, rang),
    CONSTRAINT ent_instance_siege_instance_fk FOREIGN KEY (etablissement_id, instance_id)
        REFERENCES public.ent_instance (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_instance_siege_titulaire_fk FOREIGN KEY (etablissement_id, titulaire_siege_id)
        REFERENCES public.ent_instance_siege (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_instance_siege_instance_idx ON public.ent_instance_siege (etablissement_id, instance_id);

CREATE TABLE IF NOT EXISTS public.ent_mandat (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    instance_id       UUID NOT NULL,
    siege_id          UUID NOT NULL,
    personne_id       UUID NOT NULL,
    fondement         TEXT NOT NULL,
    designant         TEXT,
    fonction_ref      UUID,
    piece_id          UUID,
    scrutin_id        UUID,
    du                DATE NOT NULL,
    au_prevu          DATE,
    clos_le           DATE,
    motif_cloture     TEXT,
    clos_par          UUID,
    remplace_mandat_id UUID,
    saisi_par         UUID NOT NULL,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_mandat_fondement_chk CHECK (fondement IN ('election', 'designation', 'de_droit', 'tirage_au_sort')),
    CONSTRAINT ent_mandat_motif_chk CHECK (motif_cloture IS NULL OR motif_cloture IN
        ('fin', 'demission', 'perte_qualite', 'deces', 'annulation', 'remplacement')),
    CONSTRAINT ent_mandat_designant_chk CHECK (designant IS NULL OR (char_length(btrim(designant)) BETWEEN 1 AND 120 AND designant !~ '[\r\n]')),
    CONSTRAINT ent_mandat_dates_chk CHECK ((au_prevu IS NULL OR au_prevu >= du) AND (clos_le IS NULL OR clos_le >= du)),
    CONSTRAINT ent_mandat_cloture_chk CHECK ((clos_le IS NULL) = (motif_cloture IS NULL) AND (clos_le IS NULL) = (clos_par IS NULL)),
    -- Un élu sort d'un scrutin ou d'un PV : jamais d'élu sans pièce (R-IVD, §20.1 IVD-104).
    CONSTRAINT ent_mandat_piece_chk CHECK (fondement <> 'election' OR piece_id IS NOT NULL OR scrutin_id IS NOT NULL),
    CONSTRAINT ent_mandat_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_mandat_instance_fk FOREIGN KEY (etablissement_id, instance_id)
        REFERENCES public.ent_instance (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_mandat_siege_fk FOREIGN KEY (etablissement_id, siege_id)
        REFERENCES public.ent_instance_siege (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_mandat_personne_fk FOREIGN KEY (etablissement_id, personne_id)
        REFERENCES public.ent_personne (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_mandat_remplace_fk FOREIGN KEY (etablissement_id, remplace_mandat_id)
        REFERENCES public.ent_mandat (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_mandat_siege_sans_chevauchement EXCLUDE USING gist (
        etablissement_id WITH =, siege_id WITH =,
        daterange(du, COALESCE(clos_le, au_prevu), '[)') WITH &&)
);
CREATE INDEX IF NOT EXISTS ent_mandat_personne_idx ON public.ent_mandat (etablissement_id, personne_id, du);
CREATE INDEX IF NOT EXISTS ent_mandat_instance_idx ON public.ent_mandat (etablissement_id, instance_id, du);

-- Un mandat ne se supprime pas et ne se réécrit pas : seuls les champs de clôture se posent, une fois (§8.3).
CREATE OR REPLACE FUNCTION public.ent_mandat_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'un mandat ne se supprime pas : il se clôt (46, §8.3)' USING ERRCODE = '42501';
    END IF;
    IF OLD.clos_le IS NOT NULL THEN
        RAISE EXCEPTION 'mandat déjà clos : il ne change plus (46, §8.3)' USING ERRCODE = '42501';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.instance_id IS DISTINCT FROM OLD.instance_id OR NEW.siege_id IS DISTINCT FROM OLD.siege_id
       OR NEW.personne_id IS DISTINCT FROM OLD.personne_id OR NEW.fondement IS DISTINCT FROM OLD.fondement
       OR NEW.designant IS DISTINCT FROM OLD.designant OR NEW.fonction_ref IS DISTINCT FROM OLD.fonction_ref
       OR NEW.piece_id IS DISTINCT FROM OLD.piece_id OR NEW.scrutin_id IS DISTINCT FROM OLD.scrutin_id
       OR NEW.du IS DISTINCT FROM OLD.du OR NEW.remplace_mandat_id IS DISTINCT FROM OLD.remplace_mandat_id
       OR NEW.saisi_par IS DISTINCT FROM OLD.saisi_par OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'un mandat ne se réécrit pas : seule sa clôture se pose (46, §8.3)' USING ERRCODE = '42501';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_mandat_garde ON public.ent_mandat;
CREATE TRIGGER ent_mandat_garde BEFORE UPDATE OR DELETE ON public.ent_mandat
    FOR EACH ROW EXECUTE FUNCTION public.ent_mandat_garde();

SELECT ent_rls_poser(ARRAY['ent_instance', 'ent_instance_siege', 'ent_mandat']);
