-- 2922 — Socle 46, lot DEM1 : élection des délégués de classe (scrutin uninominal à deux tours, R421-28).
-- (`46_INSTANCES.md` §9, §20.3, §22 ; R-IVD10 double saisie, R-IVD16 calculs déterministes et expliqués.)
--
-- * un scrutin porte sur UNE classe et UNE instance (l'assemblée des délégués) ; états : ouvert, clos, saisi, ecart,
--   tirage_requis, calcule, second_tour, proclame, annule ;
-- * les candidats sont des PERSONNES (jamais `eleve_id` : le rattachement à l'élève passe par `ent_personne`) ;
-- * les résultats papier se saisissent DEUX fois par deux personnes différentes ; un écart bloque le calcul ;
-- * résultats, attributions et tirages ne se réécrivent pas ; un scrutin proclamé ou annulé ne change plus ;
-- * un siège d'instance peut désigner une classe (délégués), un mandat peut désigner son scrutin.
-- Additive. Règle 38 : fin de tableau MIGRATIONS ; fonctions avec `search_path` ; RLS par `ent_rls_poser`.

ALTER TABLE public.ent_instance_siege ADD COLUMN IF NOT EXISTS classe_id UUID;
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_catalog.pg_constraint WHERE conname = 'ent_instance_siege_classe_fk') THEN
        ALTER TABLE public.ent_instance_siege
            ADD CONSTRAINT ent_instance_siege_classe_fk FOREIGN KEY (etablissement_id, classe_id)
            REFERENCES public.ent_classe (etablissement_id, id) ON DELETE RESTRICT;
    END IF;
END $$;

CREATE TABLE IF NOT EXISTS public.ent_scrutin (
    id                    UUID PRIMARY KEY,
    etablissement_id      UUID NOT NULL,
    instance_id           UUID NOT NULL,
    classe_id             UUID NOT NULL,
    mode_code             TEXT NOT NULL DEFAULT 'uninominal_2_tours' REFERENCES public.ref_scrutin_mode (code),
    tour                  SMALLINT NOT NULL DEFAULT 1,
    scrutin_precedent_id  UUID,
    sieges_titulaires     SMALLINT NOT NULL,
    sieges_suppleants     SMALLINT NOT NULL,
    date_scrutin          DATE NOT NULL,
    etat                  TEXT NOT NULL DEFAULT 'ouvert',
    explication           TEXT,
    proclame_le           TIMESTAMPTZ,
    cree_par              UUID NOT NULL,
    cree_le               TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le            TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_scrutin_tour_chk CHECK (tour IN (1, 2)),
    CONSTRAINT ent_scrutin_sieges_chk CHECK (sieges_titulaires BETWEEN 0 AND 10 AND sieges_suppleants BETWEEN 0 AND 10
                                             AND (tour = 2 OR sieges_suppleants <= sieges_titulaires)
                                             AND sieges_titulaires + sieges_suppleants > 0),
    CONSTRAINT ent_scrutin_etat_chk CHECK (etat IN
        ('ouvert', 'clos', 'saisi', 'ecart', 'tirage_requis', 'calcule', 'second_tour', 'proclame', 'annule')),
    CONSTRAINT ent_scrutin_proclame_chk CHECK ((etat = 'proclame') = (proclame_le IS NOT NULL)),
    CONSTRAINT ent_scrutin_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_scrutin_instance_fk FOREIGN KEY (etablissement_id, instance_id)
        REFERENCES public.ent_instance (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_scrutin_classe_fk FOREIGN KEY (etablissement_id, classe_id)
        REFERENCES public.ent_classe (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_scrutin_precedent_fk FOREIGN KEY (etablissement_id, scrutin_precedent_id)
        REFERENCES public.ent_scrutin (etablissement_id, id) ON DELETE RESTRICT
);
-- Un seul scrutin vivant par instance, classe et tour.
CREATE UNIQUE INDEX IF NOT EXISTS ent_scrutin_classe_tour_uq
    ON public.ent_scrutin (etablissement_id, instance_id, classe_id, tour) WHERE etat <> 'annule';

CREATE TABLE IF NOT EXISTS public.ent_scrutin_candidat (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    scrutin_id        UUID NOT NULL,
    personne_id       UUID NOT NULL,
    depose_par        UUID NOT NULL,
    depose_le         TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_le         TIMESTAMPTZ,
    CONSTRAINT ent_scrutin_candidat_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_scrutin_candidat_uq UNIQUE (etablissement_id, scrutin_id, personne_id),
    CONSTRAINT ent_scrutin_candidat_scrutin_fk FOREIGN KEY (etablissement_id, scrutin_id)
        REFERENCES public.ent_scrutin (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_scrutin_candidat_personne_fk FOREIGN KEY (etablissement_id, personne_id)
        REFERENCES public.ent_personne (etablissement_id, id) ON DELETE RESTRICT
);

-- Une saisie des résultats du bureau (n° 1 ou 2, par deux personnes différentes : contrôlé par l'application).
CREATE TABLE IF NOT EXISTS public.ent_scrutin_saisie (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    scrutin_id        UUID NOT NULL,
    saisie_no         SMALLINT NOT NULL,
    saisi_par         UUID NOT NULL,
    inscrits          INTEGER NOT NULL,
    votants           INTEGER NOT NULL,
    blancs            INTEGER NOT NULL,
    nuls              INTEGER NOT NULL,
    saisi_le          TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_scrutin_saisie_no_chk CHECK (saisie_no IN (1, 2)),
    CONSTRAINT ent_scrutin_saisie_chiffres_chk CHECK (inscrits >= 0 AND votants >= 0 AND blancs >= 0 AND nuls >= 0
                                                      AND votants <= inscrits AND blancs + nuls <= votants),
    CONSTRAINT ent_scrutin_saisie_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_scrutin_saisie_uq UNIQUE (etablissement_id, scrutin_id, saisie_no),
    CONSTRAINT ent_scrutin_saisie_scrutin_fk FOREIGN KEY (etablissement_id, scrutin_id)
        REFERENCES public.ent_scrutin (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_scrutin_voix (
    etablissement_id  UUID NOT NULL,
    saisie_id         UUID NOT NULL,
    candidat_id       UUID NOT NULL,
    voix              INTEGER NOT NULL CHECK (voix >= 0),
    PRIMARY KEY (saisie_id, candidat_id),
    CONSTRAINT ent_scrutin_voix_saisie_fk FOREIGN KEY (etablissement_id, saisie_id)
        REFERENCES public.ent_scrutin_saisie (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_scrutin_voix_candidat_fk FOREIGN KEY (etablissement_id, candidat_id)
        REFERENCES public.ent_scrutin_candidat (etablissement_id, id) ON DELETE RESTRICT
);

-- Attributions de sièges (ajout seul).
CREATE TABLE IF NOT EXISTS public.ent_scrutin_resultat (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    scrutin_id        UUID NOT NULL,
    candidat_id       UUID NOT NULL,
    qualite           TEXT NOT NULL,
    rang              SMALLINT NOT NULL CHECK (rang >= 1),
    voix              INTEGER NOT NULL CHECK (voix >= 0),
    etape             TEXT NOT NULL,
    mandat_id         UUID,
    cree_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_scrutin_resultat_qualite_chk CHECK (qualite IN ('titulaire', 'suppleant')),
    CONSTRAINT ent_scrutin_resultat_etape_chk CHECK (etape IN ('majorite_absolue', 'majorite_relative')),
    CONSTRAINT ent_scrutin_resultat_uq UNIQUE (etablissement_id, scrutin_id, candidat_id),
    CONSTRAINT ent_scrutin_resultat_siege_uq UNIQUE (etablissement_id, scrutin_id, qualite, rang),
    CONSTRAINT ent_scrutin_resultat_scrutin_fk FOREIGN KEY (etablissement_id, scrutin_id)
        REFERENCES public.ent_scrutin (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_scrutin_resultat_candidat_fk FOREIGN KEY (etablissement_id, candidat_id)
        REFERENCES public.ent_scrutin_candidat (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_scrutin_resultat_mandat_fk FOREIGN KEY (etablissement_id, mandat_id)
        REFERENCES public.ent_mandat (etablissement_id, id) ON DELETE RESTRICT
);

-- Tirage au sort en présence du bureau : la graine est publiée, l'ordre est rejouable (R-IVD11).
CREATE TABLE IF NOT EXISTS public.ent_scrutin_tirage (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    scrutin_id        UUID NOT NULL,
    candidat_id       UUID NOT NULL,
    rang              SMALLINT NOT NULL CHECK (rang >= 1),
    graine            TEXT NOT NULL CHECK (char_length(btrim(graine)) BETWEEN 1 AND 200),
    tire_par          UUID NOT NULL,
    tire_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_scrutin_tirage_uq UNIQUE (etablissement_id, scrutin_id, candidat_id),
    CONSTRAINT ent_scrutin_tirage_scrutin_fk FOREIGN KEY (etablissement_id, scrutin_id)
        REFERENCES public.ent_scrutin (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_scrutin_tirage_candidat_fk FOREIGN KEY (etablissement_id, candidat_id)
        REFERENCES public.ent_scrutin_candidat (etablissement_id, id) ON DELETE RESTRICT
);

DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_catalog.pg_constraint WHERE conname = 'ent_mandat_scrutin_fk') THEN
        ALTER TABLE public.ent_mandat
            ADD CONSTRAINT ent_mandat_scrutin_fk FOREIGN KEY (etablissement_id, scrutin_id)
            REFERENCES public.ent_scrutin (etablissement_id, id) ON DELETE RESTRICT;
    END IF;
END $$;

-- Résultats, tirages et attributions ne se réécrivent ni ne s'effacent ; un scrutin proclamé ou annulé ne change plus.
CREATE OR REPLACE FUNCTION public.ent_scrutin_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_TABLE_NAME = 'ent_scrutin' THEN
        IF TG_OP = 'DELETE' THEN
            RAISE EXCEPTION 'un scrutin ne se supprime pas (46, §9)' USING ERRCODE = '42501';
        END IF;
        IF OLD.etat IN ('proclame', 'annule') THEN
            RAISE EXCEPTION 'scrutin % : il ne change plus (46, §9)', OLD.etat USING ERRCODE = '42501';
        END IF;
        RETURN NEW;
    END IF;
    IF TG_TABLE_NAME = 'ent_scrutin_resultat' AND TG_OP = 'UPDATE'
       AND OLD.mandat_id IS NULL AND NEW.mandat_id IS NOT NULL
       AND (NEW.id, NEW.scrutin_id, NEW.candidat_id, NEW.qualite, NEW.rang, NEW.voix, NEW.etape)
           IS NOT DISTINCT FROM (OLD.id, OLD.scrutin_id, OLD.candidat_id, OLD.qualite, OLD.rang, OLD.voix, OLD.etape) THEN
        RETURN NEW;  -- seul le lien vers le mandat créé à la proclamation se pose, une fois
    END IF;
    RAISE EXCEPTION '% : ajout seul (46, §9)', TG_TABLE_NAME USING ERRCODE = '42501';
END;
$$;
DO $$
DECLARE t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_scrutin_resultat', 'ent_scrutin_tirage'] LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_garde', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE UPDATE OR DELETE ON public.%I FOR EACH ROW EXECUTE FUNCTION public.ent_scrutin_garde()', t || '_garde', t);
    END LOOP;
END $$;
DROP TRIGGER IF EXISTS ent_scrutin_garde ON public.ent_scrutin;
CREATE TRIGGER ent_scrutin_garde BEFORE UPDATE OR DELETE ON public.ent_scrutin
    FOR EACH ROW EXECUTE FUNCTION public.ent_scrutin_garde();

SELECT ent_rls_poser(ARRAY['ent_scrutin', 'ent_scrutin_candidat', 'ent_scrutin_saisie', 'ent_scrutin_voix',
                           'ent_scrutin_resultat', 'ent_scrutin_tirage']);
