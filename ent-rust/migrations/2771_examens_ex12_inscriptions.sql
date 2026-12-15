-- 2771 — Socle 38 examens, lot EX12 « inscriptions nationales » (`38_EXAMENS.md` §13.1 à §13.3 ; EXA-320 à 327, RG-X09, R-EX22).
--
-- 1. `ent_exa_inscription` : la préparation de l'inscription d'un élève à un examen national (série, état), avec l'état déclaré
--    dans Cyclades : préparée → saisie (déclarée) → confirmée (PDF reçu, en attente de signatures) → déposée (déclarée) ; retirée.
-- 2. `ent_exa_inscription_option` : spécialités, options, langues, EPS d'une inscription (modifiables avant la confirmation).
-- 3. `ent_exa_inscription_confirmation` : une version du PDF de confirmation (référence d'objet du socle 7 et empreinte, jamais le
--    contenu). Le contenu ne change jamais ; seule la date « signée » s'écrit, une fois, quand les signatures requises sont réunies.
-- 4. `ent_exa_inscription_signature` : la signature simple du candidat ou d'un titulaire sur **une** version de confirmation,
--    en ajout seul. Une nouvelle version de confirmation (après correction) demande de nouvelles signatures.
-- 5. `ent_exa_inscription_correction` : la demande de correction de la famille ou du candidat majeur (état civil, option, série),
--    traitée par le secrétariat.
-- Aucune pièce médicale, aucun diagnostic (R-EX11). Additive et rejouable ; fonctions à `search_path` fixé ; RLS par
-- `ent_rls_poser` ; aucune colonne JSON.

CREATE TABLE IF NOT EXISTS public.ent_exa_inscription (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    examen TEXT NOT NULL CHECK (examen IN ('dnb', 'bac_general', 'bac_techno', 'bac_pro', 'cap', 'eam', 'autre')),
    eleve_id UUID NOT NULL,
    serie TEXT CHECK (serie IS NULL OR char_length(btrim(serie)) BETWEEN 1 AND 80),
    etat TEXT NOT NULL DEFAULT 'preparee' CHECK (etat IN ('preparee', 'saisie', 'confirmee', 'deposee', 'retiree')),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    saisie_par UUID,
    saisie_le TIMESTAMPTZ,
    deposee_par UUID,
    deposee_le TIMESTAMPTZ,
    retiree_par UUID,
    retiree_le TIMESTAMPTZ,
    motif_retrait TEXT CHECK (motif_retrait IS NULL OR char_length(btrim(motif_retrait)) BETWEEN 1 AND 300),
    CONSTRAINT ent_exa_inscription_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_inscription_saisie_chk CHECK ((saisie_par IS NULL) = (saisie_le IS NULL)),
    CONSTRAINT ent_exa_inscription_deposee_chk CHECK ((deposee_par IS NULL) = (deposee_le IS NULL) AND ((etat = 'deposee') = (deposee_le IS NOT NULL) OR etat = 'retiree')),
    CONSTRAINT ent_exa_inscription_retiree_chk CHECK ((etat = 'retiree') = (retiree_le IS NOT NULL AND retiree_par IS NOT NULL AND motif_retrait IS NOT NULL)),
    CONSTRAINT ent_exa_inscription_etat_saisie_chk CHECK (etat IN ('preparee', 'retiree') OR saisie_le IS NOT NULL),
    CONSTRAINT ent_exa_inscription_annee_fk FOREIGN KEY (etablissement_id, annee_id)
        REFERENCES public.ent_annee_scolaire (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_exa_inscription_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_exa_inscription_vivante_uq
    ON public.ent_exa_inscription (etablissement_id, annee_id, examen, eleve_id) WHERE etat <> 'retiree';
CREATE INDEX IF NOT EXISTS ent_exa_inscription_eleve_idx ON public.ent_exa_inscription (etablissement_id, eleve_id);

CREATE TABLE IF NOT EXISTS public.ent_exa_inscription_option (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    inscription_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('specialite', 'option', 'lv1', 'lv2', 'lv3', 'eps')),
    code TEXT NOT NULL CHECK (char_length(btrim(code)) BETWEEN 1 AND 80),
    ajoute_par UUID NOT NULL,
    ajoute_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_inscription_option_uq UNIQUE (etablissement_id, inscription_id, nature, code),
    CONSTRAINT ent_exa_inscription_option_fk FOREIGN KEY (etablissement_id, inscription_id)
        REFERENCES public.ent_exa_inscription (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_exa_inscription_confirmation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    inscription_id UUID NOT NULL,
    version INTEGER NOT NULL CHECK (version >= 1),
    fichier_ref TEXT NOT NULL CHECK (char_length(btrim(fichier_ref)) BETWEEN 1 AND 300),
    empreinte TEXT NOT NULL CHECK (empreinte ~ '^[0-9a-f]{64}$'),
    deposee_par UUID NOT NULL,
    deposee_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    signee_le TIMESTAMPTZ,
    CONSTRAINT ent_exa_inscription_confirmation_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_exa_inscription_confirmation_version_uq UNIQUE (etablissement_id, inscription_id, version),
    CONSTRAINT ent_exa_inscription_confirmation_fk FOREIGN KEY (etablissement_id, inscription_id)
        REFERENCES public.ent_exa_inscription (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_exa_inscription_signature (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    confirmation_id UUID NOT NULL,
    user_id UUID NOT NULL,
    qualite TEXT NOT NULL CHECK (qualite IN ('candidat', 'titulaire')),
    signee_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_exa_inscription_signature_uq UNIQUE (etablissement_id, confirmation_id, user_id),
    CONSTRAINT ent_exa_inscription_signature_fk FOREIGN KEY (etablissement_id, confirmation_id)
        REFERENCES public.ent_exa_inscription_confirmation (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_exa_inscription_signature_candidat_uq
    ON public.ent_exa_inscription_signature (etablissement_id, confirmation_id) WHERE qualite = 'candidat';

CREATE TABLE IF NOT EXISTS public.ent_exa_inscription_correction (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    inscription_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('etat_civil', 'option', 'serie', 'autre')),
    texte TEXT NOT NULL CHECK (char_length(btrim(texte)) BETWEEN 1 AND 400),
    demandee_par UUID NOT NULL,
    demandee_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    etat TEXT NOT NULL DEFAULT 'ouverte' CHECK (etat IN ('ouverte', 'traitee', 'refusee')),
    traitee_par UUID,
    traitee_le TIMESTAMPTZ,
    reponse TEXT CHECK (reponse IS NULL OR char_length(btrim(reponse)) BETWEEN 1 AND 400),
    CONSTRAINT ent_exa_inscription_correction_traite_chk CHECK (
        (etat = 'ouverte') = (traitee_par IS NULL AND traitee_le IS NULL AND reponse IS NULL)
        AND ((traitee_par IS NULL) = (traitee_le IS NULL))),
    CONSTRAINT ent_exa_inscription_correction_fk FOREIGN KEY (etablissement_id, inscription_id)
        REFERENCES public.ent_exa_inscription (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_exa_inscription_correction_idx ON public.ent_exa_inscription_correction (etablissement_id, inscription_id, demandee_le);

-- Inscription : l'identité de l'inscription ne change jamais ; l'état avance (préparée → saisie → confirmée → déposée) ;
-- « confirmée → saisie » reprend après une correction ; retirée est définitif ; jamais supprimée.
CREATE OR REPLACE FUNCTION public.ent_exa_inscription_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_exa_inscription : une inscription ne se supprime pas, elle se retire' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'INSERT' THEN
        IF NEW.etat <> 'preparee' THEN
            RAISE EXCEPTION 'ent_exa_inscription : une inscription naît préparée' USING ERRCODE = '23514';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.annee_id IS DISTINCT FROM OLD.annee_id
       OR NEW.examen IS DISTINCT FROM OLD.examen OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id
       OR NEW.cree_par IS DISTINCT FROM OLD.cree_par OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'ent_exa_inscription : examen, élève et année d''une inscription ne changent pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.etat = 'retiree' THEN
        RAISE EXCEPTION 'ent_exa_inscription : une inscription retirée est définitive' USING ERRCODE = '23514';
    END IF;
    IF NEW.serie IS DISTINCT FROM OLD.serie AND OLD.etat NOT IN ('preparee', 'saisie') THEN
        RAISE EXCEPTION 'ent_exa_inscription : la série ne change plus après la confirmation, reprenez la saisie' USING ERRCODE = '23514';
    END IF;
    IF NEW.etat <> OLD.etat AND NOT ((OLD.etat = 'preparee' AND NEW.etat IN ('saisie', 'retiree'))
                                     OR (OLD.etat = 'saisie' AND NEW.etat IN ('confirmee', 'retiree'))
                                     OR (OLD.etat = 'confirmee' AND NEW.etat IN ('saisie', 'deposee', 'retiree'))
                                     OR (OLD.etat = 'deposee' AND NEW.etat = 'retiree')) THEN
        RAISE EXCEPTION 'ent_exa_inscription : transition d''état impossible' USING ERRCODE = '23514';
    END IF;
    IF NEW.etat = 'deposee' AND OLD.etat <> 'deposee' AND NOT EXISTS (
        SELECT 1 FROM public.ent_exa_inscription_confirmation c
         WHERE c.etablissement_id = NEW.etablissement_id AND c.inscription_id = NEW.id AND c.signee_le IS NOT NULL
           AND c.version = (SELECT max(c2.version) FROM public.ent_exa_inscription_confirmation c2 WHERE c2.etablissement_id = c.etablissement_id AND c2.inscription_id = c.inscription_id)) THEN
        RAISE EXCEPTION 'ent_exa_inscription : la dernière confirmation n''est pas signée' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_inscription_garde_trg ON public.ent_exa_inscription;
CREATE TRIGGER ent_exa_inscription_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_inscription
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_inscription_garde();

-- Options : on les pose et on les retire tant que l'inscription n'est pas confirmée ; jamais modifiées.
CREATE OR REPLACE FUNCTION public.ent_exa_inscription_option_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_etat TEXT;
BEGIN
    IF TG_OP = 'UPDATE' THEN
        RAISE EXCEPTION 'ent_exa_inscription_option : une option ne se modifie pas' USING ERRCODE = '23514';
    END IF;
    SELECT etat INTO v_etat FROM public.ent_exa_inscription
     WHERE etablissement_id = COALESCE(NEW.etablissement_id, OLD.etablissement_id) AND id = COALESCE(NEW.inscription_id, OLD.inscription_id);
    IF v_etat IS NULL OR v_etat NOT IN ('preparee', 'saisie') THEN
        RAISE EXCEPTION 'ent_exa_inscription_option : les options ne changent plus après la confirmation' USING ERRCODE = '23514';
    END IF;
    RETURN COALESCE(NEW, OLD);
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_inscription_option_garde_trg ON public.ent_exa_inscription_option;
CREATE TRIGGER ent_exa_inscription_option_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_inscription_option
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_inscription_option_garde();

-- Confirmation : se dépose sur une inscription saisie, numérotée sans trou ; le contenu ne change jamais ; la date « signée »
-- s'écrit une fois, et seulement si le candidat a signé cette version ; jamais supprimée.
CREATE OR REPLACE FUNCTION public.ent_exa_inscription_confirmation_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_etat TEXT;
    v_max INTEGER;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_exa_inscription_confirmation : une confirmation ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'INSERT' THEN
        SELECT etat INTO v_etat FROM public.ent_exa_inscription WHERE etablissement_id = NEW.etablissement_id AND id = NEW.inscription_id;
        IF v_etat IS DISTINCT FROM 'saisie' THEN
            RAISE EXCEPTION 'ent_exa_inscription_confirmation : l''inscription n''est pas saisie' USING ERRCODE = '23514';
        END IF;
        SELECT COALESCE(max(version), 0) INTO v_max FROM public.ent_exa_inscription_confirmation WHERE etablissement_id = NEW.etablissement_id AND inscription_id = NEW.inscription_id;
        IF NEW.version <> v_max + 1 OR NEW.signee_le IS NOT NULL THEN
            RAISE EXCEPTION 'ent_exa_inscription_confirmation : version non consécutive, ou déjà signée' USING ERRCODE = '23514';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.inscription_id IS DISTINCT FROM OLD.inscription_id
       OR NEW.version IS DISTINCT FROM OLD.version OR NEW.fichier_ref IS DISTINCT FROM OLD.fichier_ref OR NEW.empreinte IS DISTINCT FROM OLD.empreinte
       OR NEW.deposee_par IS DISTINCT FROM OLD.deposee_par OR NEW.deposee_le IS DISTINCT FROM OLD.deposee_le THEN
        RAISE EXCEPTION 'ent_exa_inscription_confirmation : le contenu d''une confirmation ne change pas, déposez une nouvelle version' USING ERRCODE = '23514';
    END IF;
    IF NEW.signee_le IS DISTINCT FROM OLD.signee_le THEN
        IF OLD.signee_le IS NOT NULL OR NEW.signee_le IS NULL THEN
            RAISE EXCEPTION 'ent_exa_inscription_confirmation : la date de signature s''écrit une fois' USING ERRCODE = '23514';
        END IF;
        IF NOT EXISTS (SELECT 1 FROM public.ent_exa_inscription_signature s
                        WHERE s.etablissement_id = NEW.etablissement_id AND s.confirmation_id = NEW.id AND s.qualite = 'candidat') THEN
            RAISE EXCEPTION 'ent_exa_inscription_confirmation : le candidat n''a pas signé' USING ERRCODE = '23514';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_inscription_confirmation_garde_trg ON public.ent_exa_inscription_confirmation;
CREATE TRIGGER ent_exa_inscription_confirmation_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_inscription_confirmation
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_inscription_confirmation_garde();

-- Signature : en ajout seul ; seulement sur la dernière version d'une confirmation non encore signée d'une inscription confirmée.
CREATE OR REPLACE FUNCTION public.ent_exa_inscription_signature_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    v_ok BOOLEAN;
BEGIN
    IF TG_OP <> 'INSERT' THEN
        RAISE EXCEPTION 'ent_exa_inscription_signature : une signature ne se modifie ni ne se supprime' USING ERRCODE = '23514';
    END IF;
    SELECT (i.etat = 'confirmee' AND c.signee_le IS NULL
            AND c.version = (SELECT max(c2.version) FROM public.ent_exa_inscription_confirmation c2 WHERE c2.etablissement_id = c.etablissement_id AND c2.inscription_id = c.inscription_id))
      INTO v_ok
      FROM public.ent_exa_inscription_confirmation c
      JOIN public.ent_exa_inscription i ON i.etablissement_id = c.etablissement_id AND i.id = c.inscription_id
     WHERE c.etablissement_id = NEW.etablissement_id AND c.id = NEW.confirmation_id;
    IF v_ok IS DISTINCT FROM true THEN
        RAISE EXCEPTION 'ent_exa_inscription_signature : cette confirmation n''est plus à signer' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_inscription_signature_garde_trg ON public.ent_exa_inscription_signature;
CREATE TRIGGER ent_exa_inscription_signature_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_exa_inscription_signature
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_inscription_signature_garde();

-- Correction : la demande ne change pas ; seul le traitement s'écrit, une fois ; jamais supprimée.
CREATE OR REPLACE FUNCTION public.ent_exa_inscription_correction_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_exa_inscription_correction : une demande ne se supprime pas' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.inscription_id IS DISTINCT FROM OLD.inscription_id
       OR NEW.nature IS DISTINCT FROM OLD.nature OR NEW.texte IS DISTINCT FROM OLD.texte
       OR NEW.demandee_par IS DISTINCT FROM OLD.demandee_par OR NEW.demandee_le IS DISTINCT FROM OLD.demandee_le
       OR (OLD.etat <> 'ouverte' AND (NEW.etat IS DISTINCT FROM OLD.etat OR NEW.traitee_par IS DISTINCT FROM OLD.traitee_par
                                      OR NEW.traitee_le IS DISTINCT FROM OLD.traitee_le OR NEW.reponse IS DISTINCT FROM OLD.reponse)) THEN
        RAISE EXCEPTION 'ent_exa_inscription_correction : la demande ne change pas, le traitement s''écrit une fois' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_exa_inscription_correction_garde_trg ON public.ent_exa_inscription_correction;
CREATE TRIGGER ent_exa_inscription_correction_garde_trg BEFORE UPDATE OR DELETE ON public.ent_exa_inscription_correction
    FOR EACH ROW EXECUTE FUNCTION public.ent_exa_inscription_correction_garde();

SELECT public.ent_rls_poser(ARRAY['ent_exa_inscription', 'ent_exa_inscription_option', 'ent_exa_inscription_confirmation',
                                  'ent_exa_inscription_signature', 'ent_exa_inscription_correction']);
