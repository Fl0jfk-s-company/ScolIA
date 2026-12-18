-- 2766 — Socle 38 examens, lot EX7 (allégé) « sujets confidentiels » (`38_EXAMENS.md` §9 ; EXA-170 à 179, R-EX14).
--
-- 1. `ent_exa_sujet` : une version d'un sujet pour une variante (standard, agrandi, police adaptée, braille, secours). On ne
--    stocke que la **référence** du fichier (objet immuable du socle 7) et son empreinte, jamais le contenu. États : déposé,
--    validé, gelé ; « compromis » à tout moment. Le contenu d'une version ne change jamais.
-- 2. `ent_exa_sujet_auteur` : les personnes qui déposent et lisent les sujets d'une épreuve en plus de la gestion.
-- 3. `ent_exa_sujet_acces` : journal **ajouté seulement** de chaque ouverture et téléchargement (qui, quand, quelle version).
-- 4. `ent_exa_sujet_impression` : trace « imprimé le … par … » (exemplaires, salle).
-- Additive et rejouable ; fonctions à `search_path` fixé ; RLS par `ent_rls_poser` ; aucune colonne JSON.

CREATE TABLE IF NOT EXISTS public.ent_exa_sujet (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    epreuve_id UUID NOT NULL,
    variante TEXT NOT NULL CHECK (variante IN ('standard', 'agrandi', 'police_adaptee', 'braille', 'secours')),
    version INTEGER NOT NULL CHECK (version >= 1),
    fichier_ref TEXT NOT NULL CHECK (char_length(btrim(fichier_ref)) BETWEEN 1 AND 300),
    empreinte TEXT NOT NULL CHECK (empreinte ~ '^[0-9a-f]{64}$'),
    etat TEXT NOT NULL DEFAULT 'depose' CHECK (etat IN ('depose', 'valide', 'gele', 'compromis')),
    depose_par UUID NOT NULL,
    depose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    valide_par UUID,
    valide_le TIMESTAMPTZ,
    gele_le TIMESTAMPTZ,
    compromis_par UUID,
    compromis_le TIMESTAMPTZ,
    CONSTRAINT ent_exa_sujet_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_sujet_version_uq UNIQUE (etablissement_id, epreuve_id, variante, version),
    CONSTRAINT ent_exa_sujet_valide_chk CHECK ((valide_par IS NULL) = (valide_le IS NULL)),
    CONSTRAINT ent_exa_sujet_compromis_chk CHECK ((compromis_par IS NULL) = (compromis_le IS NULL) AND ((etat = 'compromis') = (compromis_le IS NOT NULL))),
    CONSTRAINT ent_exa_sujet_epreuve_fk FOREIGN KEY (etablissement_id, epreuve_id)
        REFERENCES public.ent_exa_epreuve (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_exa_sujet_auteur (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    epreuve_id UUID NOT NULL,
    user_id UUID NOT NULL,
    ajoute_par UUID NOT NULL,
    ajoute_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_sujet_auteur_uq UNIQUE (etablissement_id, epreuve_id, user_id),
    CONSTRAINT ent_exa_sujet_auteur_epreuve_fk FOREIGN KEY (etablissement_id, epreuve_id)
        REFERENCES public.ent_exa_epreuve (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_exa_sujet_acces (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sujet_id UUID NOT NULL,
    user_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('ouverture', 'telechargement')),
    acces_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_sujet_acces_sujet_fk FOREIGN KEY (etablissement_id, sujet_id)
        REFERENCES public.ent_exa_sujet (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_exa_sujet_acces_sujet_idx ON public.ent_exa_sujet_acces (etablissement_id, sujet_id, acces_le);

CREATE TABLE IF NOT EXISTS public.ent_exa_sujet_impression (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sujet_id UUID NOT NULL,
    salle_epreuve_id UUID,
    exemplaires SMALLINT NOT NULL CHECK (exemplaires BETWEEN 1 AND 1000),
    imprime_par UUID NOT NULL,
    imprime_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_sujet_impression_sujet_fk FOREIGN KEY (etablissement_id, sujet_id)
        REFERENCES public.ent_exa_sujet (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_sujet_impression_salle_fk FOREIGN KEY (etablissement_id, salle_epreuve_id)
        REFERENCES public.ent_exa_salle (etablissement_id, id) ON DELETE RESTRICT
);

-- Sujet : le contenu ne change jamais ; l'état avance (déposé → validé → gelé) ou devient compromis ; jamais supprimé.
CREATE OR REPLACE FUNCTION public.ent_exa_sujet_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_etat TEXT;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_exa_sujet : un sujet ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'INSERT' THEN
        SELECT etat INTO v_etat FROM public.ent_exa_epreuve WHERE etablissement_id = NEW.etablissement_id AND id = NEW.epreuve_id;
        IF v_etat IS DISTINCT FROM 'prevue' THEN
            RAISE EXCEPTION 'ent_exa_sujet : l''épreuve n''est plus prévue' USING ERRCODE = '23514';
        END IF;
        IF NEW.etat <> 'depose' THEN
            RAISE EXCEPTION 'ent_exa_sujet : un sujet naît déposé' USING ERRCODE = '23514';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.epreuve_id IS DISTINCT FROM OLD.epreuve_id
       OR NEW.variante IS DISTINCT FROM OLD.variante OR NEW.version IS DISTINCT FROM OLD.version OR NEW.fichier_ref IS DISTINCT FROM OLD.fichier_ref
       OR NEW.empreinte IS DISTINCT FROM OLD.empreinte OR NEW.depose_par IS DISTINCT FROM OLD.depose_par OR NEW.depose_le IS DISTINCT FROM OLD.depose_le THEN
        RAISE EXCEPTION 'ent_exa_sujet : le contenu d''une version ne change pas, déposez une nouvelle version' USING ERRCODE = '23514';
    END IF;
    IF OLD.etat = 'compromis' THEN
        RAISE EXCEPTION 'ent_exa_sujet : un sujet compromis est définitif' USING ERRCODE = '23514';
    END IF;
    IF NEW.etat <> OLD.etat AND NOT ((OLD.etat = 'depose' AND NEW.etat IN ('valide', 'compromis'))
                                     OR (OLD.etat = 'valide' AND NEW.etat IN ('gele', 'compromis'))
                                     OR (OLD.etat = 'gele' AND NEW.etat = 'compromis')) THEN
        RAISE EXCEPTION 'ent_exa_sujet : transition d''état impossible' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_sujet_garde_trg ON public.ent_exa_sujet;
CREATE TRIGGER ent_exa_sujet_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_sujet
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_sujet_garde();

-- Journaux : ajoutés seulement.
CREATE OR REPLACE FUNCTION public.ent_exa_sujet_journal_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION '% : journal en ajout seulement', TG_TABLE_NAME USING ERRCODE = '23514';
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_sujet_acces_garde_trg ON public.ent_exa_sujet_acces;
CREATE TRIGGER ent_exa_sujet_acces_garde_trg BEFORE UPDATE OR DELETE ON public.ent_exa_sujet_acces
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_sujet_journal_garde();
DROP TRIGGER IF EXISTS ent_exa_sujet_impression_garde_trg ON public.ent_exa_sujet_impression;
CREATE TRIGGER ent_exa_sujet_impression_garde_trg BEFORE UPDATE OR DELETE ON public.ent_exa_sujet_impression
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_sujet_journal_garde();

SELECT public.ent_rls_poser(ARRAY['ent_exa_sujet', 'ent_exa_sujet_auteur', 'ent_exa_sujet_acces', 'ent_exa_sujet_impression']);
