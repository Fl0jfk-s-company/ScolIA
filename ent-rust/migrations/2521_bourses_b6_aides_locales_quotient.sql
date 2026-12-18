-- 2521 — Socle 26, lot B6 : aides locales (région, département, commune, établissement) et quotient familial.
-- Additive et rejouable ; RLS posée.
--
-- - `brs_aide_dispositif` : un dispositif local par année (financeur, dépense visée, plafond par élève, budget global facultatif).
--   Le règlement n'est lisible par les familles qu'une fois **publié** (`publie_le`, posé une fois).
-- - `brs_aide_attribution` : l'aide accordée à un élève. Jamais au-delà du plafond par élève ni du budget du dispositif
--   (verrou sur le dispositif). Une attribution ne se modifie pas : on l'annule avec un motif codé.
-- - `brs_quotient` : quotient familial d'un élève et d'une année, **en ajout seul** (une ligne par version ; la dernière fait foi).

CREATE TABLE IF NOT EXISTS public.brs_aide_dispositif (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_scolaire TEXT NOT NULL CHECK (annee_scolaire ~ '^[0-9]{4}-[0-9]{4}$'),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120 AND libelle !~ '[\r\n]'),
    financeur TEXT NOT NULL CHECK (financeur IN ('region', 'departement', 'commune', 'etablissement', 'autre')),
    cible TEXT NOT NULL CHECK (cible IN ('restauration', 'internat', 'scolarite', 'voyage', 'equipement', 'autre')),
    plafond_eleve_centimes BIGINT NOT NULL CHECK (plafond_eleve_centimes BETWEEN 1 AND 5000000),
    budget_centimes BIGINT CHECK (budget_centimes IS NULL OR budget_centimes BETWEEN 1 AND 100000000),
    publie_le TIMESTAMPTZ,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT brs_aide_dispositif_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT brs_aide_dispositif_libelle_uq UNIQUE (etablissement_id, annee_scolaire, libelle)
);

CREATE TABLE IF NOT EXISTS public.brs_aide_attribution (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    dispositif_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes BETWEEN 1 AND 5000000),
    statut TEXT NOT NULL DEFAULT 'accordee' CHECK (statut IN ('accordee', 'annulee')),
    motif_code TEXT CHECK (motif_code IS NULL OR motif_code IN
        ('changement_de_situation', 'erreur_de_saisie', 'depart_de_l_etablissement', 'doublon', 'autre')),
    decide_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    annule_par UUID,
    annule_le TIMESTAMPTZ,
    CONSTRAINT brs_aide_attribution_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT brs_aide_attribution_dispositif_fk FOREIGN KEY (etablissement_id, dispositif_id)
        REFERENCES public.brs_aide_dispositif (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT brs_aide_attribution_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT brs_aide_attribution_annulation_ck CHECK (
        (statut = 'accordee' AND motif_code IS NULL AND annule_par IS NULL AND annule_le IS NULL)
        OR (statut = 'annulee' AND motif_code IS NOT NULL AND annule_par IS NOT NULL AND annule_le IS NOT NULL)
    )
);
CREATE UNIQUE INDEX IF NOT EXISTS brs_aide_attribution_active_uq
    ON public.brs_aide_attribution (etablissement_id, dispositif_id, eleve_id) WHERE statut = 'accordee';
CREATE INDEX IF NOT EXISTS brs_aide_attribution_eleve_idx ON public.brs_aide_attribution (etablissement_id, eleve_id);

CREATE TABLE IF NOT EXISTS public.brs_quotient (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    annee_scolaire TEXT NOT NULL CHECK (annee_scolaire ~ '^[0-9]{4}-[0-9]{4}$'),
    version INTEGER NOT NULL CHECK (version >= 1),
    quotient_euros INTEGER NOT NULL CHECK (quotient_euros BETWEEN 0 AND 20000),
    document_id UUID,
    saisi_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT brs_quotient_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT brs_quotient_version_uq UNIQUE (etablissement_id, eleve_id, annee_scolaire, version),
    CONSTRAINT brs_quotient_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
DROP TRIGGER IF EXISTS brs_quotient_garde ON public.brs_quotient;
CREATE TRIGGER brs_quotient_garde BEFORE UPDATE OR DELETE ON public.brs_quotient
    FOR EACH ROW EXECUTE FUNCTION public.brs_ajout_seul();

-- Un dispositif ne s'efface pas ; année, financeur, cible et plafond par élève sont figés dès la première attribution ;
-- la publication se pose une fois ; le budget ne descend pas sous le total attribué.
CREATE OR REPLACE FUNCTION public.brs_aide_dispositif_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    engage BIGINT;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'brs_aide_dispositif : un dispositif ne s''efface pas' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.annee_scolaire IS DISTINCT FROM OLD.annee_scolaire OR NEW.cree_par IS DISTINCT FROM OLD.cree_par
       OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'brs_aide_dispositif : l''année d''un dispositif ne change pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.publie_le IS NOT NULL AND (NEW.publie_le IS DISTINCT FROM OLD.publie_le OR NEW.financeur IS DISTINCT FROM OLD.financeur
       OR NEW.cible IS DISTINCT FROM OLD.cible OR NEW.plafond_eleve_centimes IS DISTINCT FROM OLD.plafond_eleve_centimes
       OR NEW.libelle IS DISTINCT FROM OLD.libelle) THEN
        RAISE EXCEPTION 'brs_aide_dispositif : un règlement publié ne change plus (seul le budget peut être relevé)' USING ERRCODE = '23514';
    END IF;
    SELECT COALESCE(SUM(montant_centimes), 0) INTO engage FROM public.brs_aide_attribution
     WHERE etablissement_id = NEW.etablissement_id AND dispositif_id = NEW.id AND statut = 'accordee';
    IF NEW.budget_centimes IS NOT NULL AND NEW.budget_centimes < engage THEN
        RAISE EXCEPTION 'brs_aide_dispositif : le budget ne peut pas descendre sous les aides déjà attribuées' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS brs_aide_dispositif_garde ON public.brs_aide_dispositif;
CREATE TRIGGER brs_aide_dispositif_garde BEFORE UPDATE OR DELETE ON public.brs_aide_dispositif
    FOR EACH ROW EXECUTE FUNCTION public.brs_aide_dispositif_garde();

-- Attribution : plafond par élève et budget tenus sous verrou du dispositif ; seule l'annulation (une fois) modifie la ligne.
CREATE OR REPLACE FUNCTION public.brs_aide_attribution_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    d RECORD;
    engage BIGINT;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'brs_aide_attribution : une attribution ne s''efface pas (annulez-la avec un motif)' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'UPDATE' THEN
        IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
           OR NEW.dispositif_id IS DISTINCT FROM OLD.dispositif_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id
           OR NEW.montant_centimes IS DISTINCT FROM OLD.montant_centimes OR NEW.decide_par IS DISTINCT FROM OLD.decide_par
           OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
            RAISE EXCEPTION 'brs_aide_attribution : l''élève, le dispositif et le montant ne changent pas' USING ERRCODE = '23514';
        END IF;
        IF OLD.statut = 'annulee' THEN
            RAISE EXCEPTION 'brs_aide_attribution : une attribution annulée ne change plus' USING ERRCODE = '23514';
        END IF;
        RETURN NEW;
    END IF;
    SELECT plafond_eleve_centimes, budget_centimes INTO d FROM public.brs_aide_dispositif
     WHERE etablissement_id = NEW.etablissement_id AND id = NEW.dispositif_id FOR UPDATE;
    IF NEW.montant_centimes > d.plafond_eleve_centimes THEN
        RAISE EXCEPTION 'brs_aide_attribution : le plafond par élève du dispositif serait dépassé' USING ERRCODE = '23514';
    END IF;
    IF d.budget_centimes IS NOT NULL THEN
        SELECT COALESCE(SUM(montant_centimes), 0) INTO engage FROM public.brs_aide_attribution
         WHERE etablissement_id = NEW.etablissement_id AND dispositif_id = NEW.dispositif_id AND statut = 'accordee';
        IF engage + NEW.montant_centimes > d.budget_centimes THEN
            RAISE EXCEPTION 'brs_aide_attribution : le budget du dispositif serait dépassé' USING ERRCODE = '23514';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS brs_aide_attribution_garde ON public.brs_aide_attribution;
CREATE TRIGGER brs_aide_attribution_garde BEFORE INSERT OR UPDATE OR DELETE ON public.brs_aide_attribution
    FOR EACH ROW EXECUTE FUNCTION public.brs_aide_attribution_garde();

SELECT ent_rls_poser(ARRAY['brs_aide_dispositif', 'brs_aide_attribution', 'brs_quotient']);
