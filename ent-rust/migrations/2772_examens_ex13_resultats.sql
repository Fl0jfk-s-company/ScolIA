-- 2772 — Socle 38 examens, lot EX13 (allégé) « résultats officiels et remise des diplômes » (`38_EXAMENS.md` §13.5 ; EXA-340, 341, 344 à 346 ; R-EX25, CEX-41, CEX-42, CEX-44).
--
-- 1. `ent_exa_resultat_officiel` : le résultat officiel d'un élève à un examen national (décision, mention, moyenne si communiquée),
--    rapatrié par le secrétariat (saisie ou tableur). Il n'est visible de l'élève et des titulaires d'un mineur qu'une fois **publié**, et la
--    publication n'a lieu qu'à partir de la date nationale du calendrier (R-EX25, gardée côté service). Une fois publié, il ne se
--    corrige plus, sauf le passage du second groupe à sa décision finale.
-- 2. `ent_exa_diplome` : la réception d'un diplôme (admis publié) et sa remise (main propre, cérémonie, courrier, mandataire),
--    écrite une seule fois.
-- Additive et rejouable ; fonctions à `search_path` fixé ; RLS par `ent_rls_poser` ; aucune colonne JSON.

CREATE TABLE IF NOT EXISTS public.ent_exa_resultat_officiel (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    examen_code TEXT NOT NULL CHECK (examen_code ~ '^[a-z][a-z0-9_]{1,39}$'),
    session_libelle TEXT NOT NULL CHECK (char_length(btrim(session_libelle)) BETWEEN 1 AND 60),
    decision TEXT NOT NULL CHECK (decision IN ('admis', 'ajourne', 'second_groupe', 'admis_apres_second_groupe', 'absent')),
    mention TEXT CHECK (mention IS NULL OR mention IN ('assez_bien', 'bien', 'tres_bien', 'felicitations')),
    moyenne NUMERIC(5, 2) CHECK (moyenne IS NULL OR moyenne BETWEEN 0 AND 20),
    date_resultat DATE NOT NULL,
    source TEXT NOT NULL CHECK (source IN ('saisie', 'tableur')),
    saisi_par UUID NOT NULL,
    saisi_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    publie_le TIMESTAMPTZ,
    publie_par UUID,
    CONSTRAINT ent_exa_resultat_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_resultat_eleve_examen_uq UNIQUE (etablissement_id, eleve_id, examen_code, session_libelle),
    CONSTRAINT ent_exa_resultat_publie_chk CHECK ((publie_le IS NULL) = (publie_par IS NULL)),
    CONSTRAINT ent_exa_resultat_mention_chk CHECK (mention IS NULL OR decision IN ('admis', 'admis_apres_second_groupe')),
    CONSTRAINT ent_exa_resultat_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_exa_resultat_examen_idx ON public.ent_exa_resultat_officiel (etablissement_id, examen_code, session_libelle);

CREATE TABLE IF NOT EXISTS public.ent_exa_diplome (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    resultat_id UUID NOT NULL,
    recu_le DATE NOT NULL,
    recu_par UUID NOT NULL,
    remis_le TIMESTAMPTZ,
    remis_par UUID,
    mode TEXT CHECK (mode IS NULL OR mode IN ('main_propre', 'ceremonie', 'courrier', 'mandataire')),
    tiers_nom TEXT CHECK (tiers_nom IS NULL OR char_length(btrim(tiers_nom)) BETWEEN 1 AND 200),
    CONSTRAINT ent_exa_diplome_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_diplome_resultat_uq UNIQUE (etablissement_id, resultat_id),
    CONSTRAINT ent_exa_diplome_remise_chk CHECK ((remis_le IS NULL) = (mode IS NULL) AND (remis_le IS NULL) = (remis_par IS NULL)),
    CONSTRAINT ent_exa_diplome_tiers_chk CHECK (CASE WHEN mode = 'mandataire' THEN tiers_nom IS NOT NULL ELSE tiers_nom IS NULL END),
    CONSTRAINT ent_exa_diplome_resultat_fk FOREIGN KEY (etablissement_id, resultat_id)
        REFERENCES public.ent_exa_resultat_officiel (etablissement_id, id) ON DELETE RESTRICT
);

-- Résultat : jamais supprimé ; identité figée (sauf l'élève pendant une fusion de fiches, seul champ changé) ; une fois publié, seul le second groupe se règle (décision finale, jamais datée du futur), la publication ne se défait pas.
CREATE OR REPLACE FUNCTION public.ent_exa_resultat_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_exa_resultat_officiel : un résultat ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'INSERT' THEN
        IF NEW.publie_le IS NOT NULL THEN
            RAISE EXCEPTION 'ent_exa_resultat_officiel : un résultat naît non publié' USING ERRCODE = '23514';
        END IF;
        RETURN NEW;
    END IF;
    IF public.ent_fusion_en_cours() AND (to_jsonb(NEW) - 'eleve_id') = (to_jsonb(OLD) - 'eleve_id') THEN
        RETURN NEW;
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id
       OR NEW.examen_code IS DISTINCT FROM OLD.examen_code OR NEW.session_libelle IS DISTINCT FROM OLD.session_libelle THEN
        RAISE EXCEPTION 'ent_exa_resultat_officiel : l''élève, l''examen et la session ne changent pas' USING ERRCODE = '23514';
    END IF;
    IF NEW.publie_le IS NOT NULL AND NEW.date_resultat > public.ent_aujourdhui_etab(NEW.etablissement_id) THEN
        RAISE EXCEPTION 'ent_exa_resultat_officiel : un résultat publié n''est pas daté du futur' USING ERRCODE = '23514';
    END IF;
    IF OLD.publie_le IS NOT NULL THEN
        IF NEW.publie_le IS DISTINCT FROM OLD.publie_le OR NEW.publie_par IS DISTINCT FROM OLD.publie_par THEN
            RAISE EXCEPTION 'ent_exa_resultat_officiel : la publication ne se défait pas' USING ERRCODE = '23514';
        END IF;
        IF (NEW.decision, NEW.mention, NEW.moyenne, NEW.date_resultat) IS DISTINCT FROM (OLD.decision, OLD.mention, OLD.moyenne, OLD.date_resultat)
           AND NOT (OLD.decision = 'second_groupe' AND NEW.decision IN ('admis_apres_second_groupe', 'ajourne', 'absent')) THEN
            RAISE EXCEPTION 'ent_exa_resultat_officiel : un résultat publié ne se corrige pas (sauf le second groupe)' USING ERRCODE = '23514';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_resultat_garde_trg ON public.ent_exa_resultat_officiel;
CREATE TRIGGER ent_exa_resultat_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_resultat_officiel
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_resultat_garde();

-- Diplôme : seulement pour un admis dont le résultat est publié ; la remise s'écrit une fois ; jamais supprimé.
CREATE OR REPLACE FUNCTION public.ent_exa_diplome_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_decision TEXT;
    v_publie TIMESTAMPTZ;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_exa_diplome : un diplôme ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'INSERT' THEN
        SELECT decision, publie_le INTO v_decision, v_publie FROM public.ent_exa_resultat_officiel
         WHERE etablissement_id = NEW.etablissement_id AND id = NEW.resultat_id;
        IF v_publie IS NULL OR v_decision NOT IN ('admis', 'admis_apres_second_groupe') THEN
            RAISE EXCEPTION 'ent_exa_diplome : seul un admis dont le résultat est publié a un diplôme' USING ERRCODE = '23514';
        END IF;
        IF NEW.remis_le IS NOT NULL THEN
            RAISE EXCEPTION 'ent_exa_diplome : un diplôme est d''abord reçu, puis remis' USING ERRCODE = '23514';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.resultat_id IS DISTINCT FROM OLD.resultat_id
       OR NEW.recu_le IS DISTINCT FROM OLD.recu_le OR NEW.recu_par IS DISTINCT FROM OLD.recu_par
       OR (OLD.remis_le IS NOT NULL AND (NEW.remis_le IS DISTINCT FROM OLD.remis_le OR NEW.remis_par IS DISTINCT FROM OLD.remis_par
                                          OR NEW.mode IS DISTINCT FROM OLD.mode OR NEW.tiers_nom IS DISTINCT FROM OLD.tiers_nom)) THEN
        RAISE EXCEPTION 'ent_exa_diplome : la réception est figée et la remise s''écrit une fois' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_diplome_garde_trg ON public.ent_exa_diplome;
CREATE TRIGGER ent_exa_diplome_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_diplome
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_diplome_garde();

SELECT public.ent_rls_poser(ARRAY['ent_exa_resultat_officiel', 'ent_exa_diplome']);
