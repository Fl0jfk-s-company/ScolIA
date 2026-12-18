-- 2914 — Socle 45 (CDI), lot BIB4 : séries de classe et prêt à l'internat (`45_CDI.md` §10.2, CDI-157 à CDI-160, CCD-18, R-CDI22).
-- Une série est un prêt en lot d'une même notice à un professeur : un prêt par exemplaire (origine `serie`), tous rattachés à
-- la série. L'attribution à un élève est facultative et nominative : elle n'existe que tant que l'exemplaire n'est pas rendu
-- (minimisation, R-CDI1) ; au retour l'élève est détaché dans la même transaction. Un exemplaire manquant reste donc
-- rattaché au professeur (emprunteur du prêt) et, s'il y en a une, à l'élève attributaire (CCD-18).
-- Le prêt à l'internat n'a pas de table : c'est un prêt d'origine `internat`, réservé aux cartes de la catégorie `eleve_interne`.
-- Additive et rejouable. Règle 38 : en fin de tableau MIGRATIONS ; RLS par `ent_rls_poser`. Numéro de la réserve 2913–2918.

CREATE TABLE IF NOT EXISTS public.ent_pret_serie (
    id                      UUID PRIMARY KEY,
    etablissement_id        UUID NOT NULL,
    notice_id               UUID NOT NULL,
    professeur_personne_id  UUID NOT NULL REFERENCES public.ent_personne (id),
    ouverte_le              TIMESTAMPTZ NOT NULL DEFAULT now(),
    ouverte_par             UUID,
    close_le                TIMESTAMPTZ,
    cree_le                 TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_pret_serie_etab_id_uniq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_pret_serie_notice_fkey FOREIGN KEY (etablissement_id, notice_id)
        REFERENCES public.ent_cdi_notice (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_pret_serie_prof_idx ON public.ent_pret_serie (etablissement_id, professeur_personne_id, ouverte_le DESC);
CREATE INDEX IF NOT EXISTS ent_pret_serie_ouverte_idx ON public.ent_pret_serie (etablissement_id) WHERE close_le IS NULL;

-- Rattachement d'un prêt à sa série (additif). Un prêt d'origine `serie` a une série, et réciproquement.
ALTER TABLE public.ent_pret ADD COLUMN IF NOT EXISTS serie_pret_id UUID;
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_pret_serie_fkey' AND conrelid = 'public.ent_pret'::regclass) THEN
        ALTER TABLE public.ent_pret ADD CONSTRAINT ent_pret_serie_fkey FOREIGN KEY (etablissement_id, serie_pret_id)
            REFERENCES public.ent_pret_serie (etablissement_id, id);
    END IF;
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_pret_serie_origine_chk' AND conrelid = 'public.ent_pret'::regclass) THEN
        ALTER TABLE public.ent_pret ADD CONSTRAINT ent_pret_serie_origine_chk CHECK ((origine = 'serie') = (serie_pret_id IS NOT NULL));
    END IF;
END
$$;
CREATE INDEX IF NOT EXISTS ent_pret_serie_pret_idx ON public.ent_pret (etablissement_id, serie_pret_id) WHERE serie_pret_id IS NOT NULL;

CREATE TABLE IF NOT EXISTS public.ent_pret_serie_attribution (
    id                UUID PRIMARY KEY,
    etablissement_id  UUID NOT NULL,
    serie_id          UUID NOT NULL,
    exemplaire_id     UUID NOT NULL,
    eleve_id          UUID,
    du                TIMESTAMPTZ NOT NULL DEFAULT now(),
    au                TIMESTAMPTZ,
    attribue_par      UUID,
    -- Active : un élève ; terminée : plus de lien nominatif.
    CONSTRAINT ent_pret_serie_attrib_chk CHECK ((au IS NULL) = (eleve_id IS NOT NULL)),
    CONSTRAINT ent_pret_serie_attrib_serie_fkey FOREIGN KEY (etablissement_id, serie_id)
        REFERENCES public.ent_pret_serie (etablissement_id, id),
    CONSTRAINT ent_pret_serie_attrib_exemplaire_fkey FOREIGN KEY (etablissement_id, exemplaire_id)
        REFERENCES public.ent_exemplaire (etablissement_id, id),
    CONSTRAINT ent_pret_serie_attrib_eleve_fkey FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id)
);
-- Un exemplaire n'est attribué qu'à un élève à la fois ; un élève peut tenir plusieurs exemplaires de séries différentes.
CREATE UNIQUE INDEX IF NOT EXISTS ent_pret_serie_attrib_active_uq
    ON public.ent_pret_serie_attribution (etablissement_id, serie_id, exemplaire_id) WHERE au IS NULL;
CREATE INDEX IF NOT EXISTS ent_pret_serie_attrib_serie_idx ON public.ent_pret_serie_attribution (etablissement_id, serie_id);

-- Ni suppression, ni retour en arrière : une série close reste close, une attribution terminée ne change plus.
CREATE OR REPLACE FUNCTION public.ent_trg_pret_serie_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'CDI : une série et ses attributions ne se suppriment pas' USING ERRCODE = 'check_violation';
    END IF;
    IF TG_TABLE_NAME = 'ent_pret_serie' THEN
        IF (NEW.id, NEW.etablissement_id, NEW.notice_id, NEW.professeur_personne_id, NEW.ouverte_le)
           IS DISTINCT FROM (OLD.id, OLD.etablissement_id, OLD.notice_id, OLD.professeur_personne_id, OLD.ouverte_le) THEN
            RAISE EXCEPTION 'CDI : notice et professeur d''une série sont figés' USING ERRCODE = 'check_violation';
        END IF;
        IF OLD.close_le IS NOT NULL AND NEW.close_le IS DISTINCT FROM OLD.close_le THEN
            RAISE EXCEPTION 'CDI : une série close ne se rouvre pas' USING ERRCODE = 'check_violation';
        END IF;
    ELSE
        IF (NEW.id, NEW.etablissement_id, NEW.serie_id, NEW.exemplaire_id, NEW.du)
           IS DISTINCT FROM (OLD.id, OLD.etablissement_id, OLD.serie_id, OLD.exemplaire_id, OLD.du) THEN
            RAISE EXCEPTION 'CDI : identité d''une attribution figée' USING ERRCODE = 'check_violation';
        END IF;
        IF OLD.au IS NOT NULL THEN
            RAISE EXCEPTION 'CDI : une attribution terminée ne change plus' USING ERRCODE = 'check_violation';
        END IF;
    END IF;
    RETURN NEW;
END
$$;
DROP TRIGGER IF EXISTS ent_pret_serie_garde ON public.ent_pret_serie;
CREATE TRIGGER ent_pret_serie_garde BEFORE UPDATE OR DELETE ON public.ent_pret_serie
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_pret_serie_garde();
DROP TRIGGER IF EXISTS ent_pret_serie_attrib_garde ON public.ent_pret_serie_attribution;
CREATE TRIGGER ent_pret_serie_attrib_garde BEFORE UPDATE OR DELETE ON public.ent_pret_serie_attribution
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_pret_serie_garde();

SELECT ent_rls_poser(ARRAY['ent_pret_serie', 'ent_pret_serie_attribution']);
