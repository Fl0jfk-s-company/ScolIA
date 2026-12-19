-- Socle 41 (internat), lot I7 « Familles et élèves », première tranche (a) : bilan de la semaine — migration 2831.
-- Réf. : docs/socles/41_INTERNAT.md §14.4, §19.10 (INT-203, INT-204), §20 (R-IT7, R-IT9), §24 ; S-4114.
--
-- Contenu :
--   1. `ent_internat_bilan` : un bilan par interne et par semaine (lundi), en brouillon puis publié par une personne
--      (jamais d'envoi automatique d'un texte non relu) ; une fois publié, plus rien ne change ;
--   2. `ent_internat_bilan_ligne` : lignes typées (nuits, absence, retard, fait publié, sortie à venir), texte court
--      relu ; un fait de liaison ne figure que dans UN seul bilan (R-IT9 : un fait n'est vu des titulaires que publié
--      dans le bilan, par une personne).
--
-- Aucune donnée de santé (R-IT6) : le texte d'une ligne est borné à 500 caractères et contrôlé par le service. Aucune
-- colonne JSON (D-036). Additive et rejouable (E8).

CREATE TABLE IF NOT EXISTS public.ent_internat_bilan (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    -- Lundi de la semaine couverte (les nuits du lundi soir au dimanche soir).
    semaine_du DATE NOT NULL,
    etat TEXT NOT NULL DEFAULT 'brouillon' CHECK (etat IN ('brouillon', 'publie')),
    genere_le TIMESTAMPTZ NOT NULL,
    genere_par UUID NOT NULL REFERENCES public.ent_user (id),
    publie_par UUID REFERENCES public.ent_user (id),
    publie_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_internat_bilan_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_internat_bilan_semaine_uq UNIQUE (etablissement_id, eleve_id, semaine_du),
    CONSTRAINT ent_internat_bilan_eleve_cfk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id),
    CONSTRAINT ent_internat_bilan_lundi_chk CHECK (extract(isodow FROM semaine_du) = 1),
    CONSTRAINT ent_internat_bilan_publication_chk CHECK (
        (etat = 'publie') = (publie_par IS NOT NULL AND publie_le IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS ent_internat_bilan_semaine_idx
    ON public.ent_internat_bilan (etablissement_id, semaine_du, etat);

CREATE TABLE IF NOT EXISTS public.ent_internat_bilan_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    bilan_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('nuits', 'absence', 'retard', 'fait_publie', 'sortie_a_venir')),
    liaison_id UUID,
    texte TEXT NOT NULL CHECK (char_length(btrim(texte)) BETWEEN 1 AND 500),
    rang INTEGER NOT NULL DEFAULT 0,
    -- Texte corrigé par la personne qui relit : le recalcul de la publication le respecte.
    modifiee BOOLEAN NOT NULL DEFAULT false,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_internat_bilan_ligne_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_internat_bilan_ligne_bilan_cfk FOREIGN KEY (etablissement_id, bilan_id)
        REFERENCES public.ent_internat_bilan (etablissement_id, id),
    CONSTRAINT ent_internat_bilan_ligne_liaison_cfk FOREIGN KEY (etablissement_id, liaison_id)
        REFERENCES public.ent_internat_liaison (etablissement_id, id),
    CONSTRAINT ent_internat_bilan_ligne_fait_chk CHECK ((nature = 'fait_publie') = (liaison_id IS NOT NULL))
);
-- Un fait de liaison ne se publie que dans un seul bilan.
CREATE UNIQUE INDEX IF NOT EXISTS ent_internat_bilan_ligne_liaison_uq
    ON public.ent_internat_bilan_ligne (etablissement_id, liaison_id) WHERE liaison_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS ent_internat_bilan_ligne_bilan_idx
    ON public.ent_internat_bilan_ligne (etablissement_id, bilan_id, rang);

-- ───────────────────────── Gardes ─────────────────────────
-- Bilan : jamais supprimé ; l'identité ne change pas ; un bilan publié est figé.
CREATE OR REPLACE FUNCTION public.ent_internat_bilan_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_internat_bilan : suppression interdite (R-IT3)' USING ERRCODE = '42501';
    END IF;
    IF OLD.etat = 'publie' THEN
        RAISE EXCEPTION 'bilan publié : plus rien ne change' USING ERRCODE = '42501';
    END IF;
    IF (OLD.id, OLD.etablissement_id, OLD.eleve_id, OLD.semaine_du, OLD.cree_le)
       IS DISTINCT FROM (NEW.id, NEW.etablissement_id, NEW.eleve_id, NEW.semaine_du, NEW.cree_le) THEN
        RAISE EXCEPTION 'bilan : l''identité ne se modifie pas' USING ERRCODE = '42501';
    END IF;
    RETURN NEW;
END
$$;
DROP TRIGGER IF EXISTS ent_internat_bilan_garde ON public.ent_internat_bilan;
CREATE TRIGGER ent_internat_bilan_garde BEFORE UPDATE OR DELETE ON public.ent_internat_bilan
    FOR EACH ROW EXECUTE FUNCTION public.ent_internat_bilan_garde();

-- Ligne : modifiable seulement tant que le bilan est un brouillon ; jamais déplacée d'un bilan à l'autre.
CREATE OR REPLACE FUNCTION public.ent_internat_bilan_ligne_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    cible UUID;
    etab UUID;
    e TEXT;
BEGIN
    IF TG_OP = 'DELETE' THEN
        cible := OLD.bilan_id;
        etab := OLD.etablissement_id;
    ELSE
        cible := NEW.bilan_id;
        etab := NEW.etablissement_id;
    END IF;
    IF TG_OP = 'UPDATE' AND (OLD.bilan_id, OLD.etablissement_id, OLD.nature, OLD.liaison_id)
       IS DISTINCT FROM (NEW.bilan_id, NEW.etablissement_id, NEW.nature, NEW.liaison_id) THEN
        RAISE EXCEPTION 'ligne de bilan : la nature et le bilan ne se modifient pas' USING ERRCODE = '42501';
    END IF;
    SELECT b.etat INTO e FROM public.ent_internat_bilan b WHERE b.etablissement_id = etab AND b.id = cible;
    IF e IS DISTINCT FROM 'brouillon' THEN
        RAISE EXCEPTION 'bilan publié : les lignes sont figées' USING ERRCODE = '42501';
    END IF;
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    RETURN NEW;
END
$$;
DROP TRIGGER IF EXISTS ent_internat_bilan_ligne_garde ON public.ent_internat_bilan_ligne;
CREATE TRIGGER ent_internat_bilan_ligne_garde BEFORE INSERT OR UPDATE OR DELETE ON public.ent_internat_bilan_ligne
    FOR EACH ROW EXECUTE FUNCTION public.ent_internat_bilan_ligne_garde();

-- ───────────────────────── TRUNCATE interdit, RLS ─────────────────────────
DO $$
DECLARE
    t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_internat_bilan', 'ent_internat_bilan_ligne']
    LOOP
        EXECUTE format('DROP TRIGGER IF EXISTS %I ON public.%I', t || '_sans_truncate', t);
        EXECUTE format('CREATE TRIGGER %I BEFORE TRUNCATE ON public.%I FOR EACH STATEMENT '
                       'EXECUTE FUNCTION public.ent_internat_sans_truncate()', t || '_sans_truncate', t);
    END LOOP;
END
$$;

SELECT public.ent_rls_poser(ARRAY['ent_internat_bilan', 'ent_internat_bilan_ligne']);
