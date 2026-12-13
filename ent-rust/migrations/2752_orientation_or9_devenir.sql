-- Socle 37, lot OR9 : devenir des anciens élèves (§13), consentements du réseau d'anciens.
--
-- 1. `ent_ori_devenir` : situation codée, datée, avec sa source ; une ligne active par élève et année de référence ; l'effacement est un droit
--    de l'ancien élève (COR-30) et est définitif.
-- 2. `ent_ori_consentement_ancien` : consentement daté et révocable (recontact pour intervenir, questionnaire de devenir).
-- Aucune colonne JSON.

CREATE TABLE IF NOT EXISTS public.ent_ori_devenir (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    annee_id UUID NOT NULL,
    situation TEXT NOT NULL CHECK (situation IN ('etudes_superieures', 'lycee', 'apprentissage', 'emploi', 'service_civique', 'recherche', 'autre', 'inconnue')),
    formation TEXT CHECK (formation IS NULL OR char_length(btrim(formation)) BETWEEN 1 AND 300),
    uai TEXT CHECK (uai IS NULL OR uai ~ '^[0-9]{7}[A-Z]$'),
    source TEXT NOT NULL CHECK (source IN ('affectation', 'admission', 'etablissement_accueil', 'declaration', 'secretariat')),
    le DATE NOT NULL,
    saisi_par UUID,
    efface_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ori_devenir_uq UNIQUE (etablissement_id, eleve_id, annee_id),
    CONSTRAINT ent_ori_devenir_efface_chk CHECK (efface_le IS NULL OR (formation IS NULL AND uai IS NULL AND situation = 'inconnue')),
    CONSTRAINT ent_ori_devenir_annee_fk FOREIGN KEY (etablissement_id, annee_id)
        REFERENCES public.ent_annee_scolaire (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_ori_devenir_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_ori_consentement_ancien (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('recontact_intervention', 'questionnaire_devenir')),
    donne_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_le TIMESTAMPTZ,
    CONSTRAINT ent_ori_consentement_ancien_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_ori_consentement_ancien_actif_uq ON public.ent_ori_consentement_ancien (etablissement_id, eleve_id, nature) WHERE retire_le IS NULL;

-- Devenir : aucune suppression ; identité figée ; une situation effacée reste effacée.
CREATE OR REPLACE FUNCTION public.ent_ori_devenir_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_ori_devenir : une situation ne se supprime pas (elle s''efface)' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id
       OR NEW.annee_id IS DISTINCT FROM OLD.annee_id THEN
        RAISE EXCEPTION 'ent_ori_devenir : élève et année ne changent pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.efface_le IS NOT NULL THEN
        RAISE EXCEPTION 'ent_ori_devenir : une situation effacée ne se modifie plus' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_ori_devenir_garde_trg ON public.ent_ori_devenir;
CREATE TRIGGER ent_ori_devenir_garde_trg BEFORE UPDATE OR DELETE ON public.ent_ori_devenir
    FOR EACH ROW EXECUTE FUNCTION public.ent_ori_devenir_garde();

-- Consentement : aucune suppression ; seul le retrait (une fois) se modifie.
CREATE OR REPLACE FUNCTION public.ent_ori_consentement_ancien_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_ori_consentement_ancien : un consentement ne se supprime pas (il se retire)' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id
       OR NEW.nature IS DISTINCT FROM OLD.nature OR NEW.donne_le IS DISTINCT FROM OLD.donne_le THEN
        RAISE EXCEPTION 'ent_ori_consentement_ancien : seul le retrait se modifie' USING ERRCODE = '23514';
    END IF;
    IF OLD.retire_le IS NOT NULL THEN
        RAISE EXCEPTION 'ent_ori_consentement_ancien : un consentement retiré ne se modifie plus' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_ori_consentement_ancien_garde_trg ON public.ent_ori_consentement_ancien;
CREATE TRIGGER ent_ori_consentement_ancien_garde_trg BEFORE UPDATE OR DELETE ON public.ent_ori_consentement_ancien
    FOR EACH ROW EXECUTE FUNCTION public.ent_ori_consentement_ancien_garde();

SELECT public.ent_rls_poser(ARRAY['ent_ori_devenir', 'ent_ori_consentement_ancien']);
