-- 2522 — Socle 26, lots B7 et B7b : primes attachées à une bourse accordée, recours et nouvelle demande après refus.
-- Additive et rejouable ; RLS posée.
--
-- - `brs_prime` : prime d'internat, d'équipement, de reprise d'études ou bourse au mérite, **ligne d'accord distincte** d'un
--   dossier accordé (§3 bis). Une prime active par nature et par dossier ; on l'annule avec un motif codé, on ne la modifie pas.
--   Le cumul de la bourse et de ses primes reste sous 4 000 € (§8 de la conception).
-- - `brs_recours` : contestation d'un refus ou changement de situation. Un seul recours ouvert par dossier. Accepté, il
--   donne lieu à un **dossier de remplacement** (lien `dossier_remplacant_id`) : l'index d'unicité du dossier actif cesse donc de
--   compter les dossiers refusés ; le service continue d'interdire un second dossier tant qu'aucun recours n'est accepté.

DROP INDEX IF EXISTS public.brs_dossier_actif_uq;
CREATE UNIQUE INDEX IF NOT EXISTS brs_dossier_actif_uq
    ON public.brs_dossier (etablissement_id, campagne_id, eleve_id) WHERE statut NOT IN ('annulee', 'refusee');

CREATE TABLE IF NOT EXISTS public.brs_prime (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    dossier_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('internat', 'equipement', 'reprise_etudes', 'merite')),
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes BETWEEN 1 AND 200000),
    statut TEXT NOT NULL DEFAULT 'accordee' CHECK (statut IN ('accordee', 'annulee')),
    motif_code TEXT CHECK (motif_code IS NULL OR motif_code IN ('changement_de_situation', 'erreur_de_saisie', 'depart_de_l_etablissement', 'doublon', 'autre')),
    decide_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    annule_par UUID,
    annule_le TIMESTAMPTZ,
    CONSTRAINT brs_prime_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT brs_prime_dossier_fk FOREIGN KEY (etablissement_id, dossier_id)
        REFERENCES public.brs_dossier (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT brs_prime_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT brs_prime_annulation_ck CHECK (
        (statut = 'accordee' AND motif_code IS NULL AND annule_par IS NULL AND annule_le IS NULL)
        OR (statut = 'annulee' AND motif_code IS NOT NULL AND annule_par IS NOT NULL AND annule_le IS NOT NULL)
    )
);
CREATE UNIQUE INDEX IF NOT EXISTS brs_prime_active_uq ON public.brs_prime (etablissement_id, dossier_id, nature) WHERE statut = 'accordee';
CREATE INDEX IF NOT EXISTS brs_prime_eleve_idx ON public.brs_prime (etablissement_id, eleve_id);

CREATE OR REPLACE FUNCTION public.brs_prime_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    d RECORD;
    primes BIGINT;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'brs_prime : une prime ne s''efface pas (annulez-la avec un motif)' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'UPDATE' THEN
        IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
           OR NEW.dossier_id IS DISTINCT FROM OLD.dossier_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id
           OR NEW.nature IS DISTINCT FROM OLD.nature OR NEW.montant_centimes IS DISTINCT FROM OLD.montant_centimes
           OR NEW.decide_par IS DISTINCT FROM OLD.decide_par OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
            RAISE EXCEPTION 'brs_prime : le dossier, la nature et le montant ne changent pas' USING ERRCODE = '23514';
        END IF;
        IF OLD.statut = 'annulee' THEN
            RAISE EXCEPTION 'brs_prime : une prime annulée ne change plus' USING ERRCODE = '23514';
        END IF;
        RETURN NEW;
    END IF;
    -- Le verrou de la ligne du dossier sérialise les primes concurrentes d'un même dossier.
    SELECT statut, eleve_id, montant_annuel_centimes INTO d FROM public.brs_dossier
     WHERE etablissement_id = NEW.etablissement_id AND id = NEW.dossier_id FOR UPDATE;
    IF d.statut IS DISTINCT FROM 'accordee' THEN
        RAISE EXCEPTION 'brs_prime : une prime se rattache à un dossier de bourse accordé' USING ERRCODE = '23514';
    END IF;
    IF d.eleve_id IS DISTINCT FROM NEW.eleve_id THEN
        RAISE EXCEPTION 'brs_prime : la prime porte sur l''élève du dossier' USING ERRCODE = '23514';
    END IF;
    SELECT COALESCE(SUM(montant_centimes), 0) INTO primes FROM public.brs_prime
     WHERE etablissement_id = NEW.etablissement_id AND dossier_id = NEW.dossier_id AND statut = 'accordee';
    IF d.montant_annuel_centimes + primes + NEW.montant_centimes > 400000 THEN
        RAISE EXCEPTION 'brs_prime : le cumul de la bourse et de ses primes dépasserait 4 000 €' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS brs_prime_garde ON public.brs_prime;
CREATE TRIGGER brs_prime_garde BEFORE INSERT OR UPDATE OR DELETE ON public.brs_prime
    FOR EACH ROW EXECUTE FUNCTION public.brs_prime_garde();

CREATE TABLE IF NOT EXISTS public.brs_recours (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    dossier_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('contestation', 'changement_de_situation')),
    statut TEXT NOT NULL DEFAULT 'depose' CHECK (statut IN ('depose', 'accepte', 'rejete')),
    motif_code TEXT NOT NULL CHECK (motif_code IN ('erreur_de_l_administration', 'pieces_nouvelles', 'changement_de_situation', 'autre')),
    dossier_remplacant_id UUID,
    decide_par UUID,
    decide_le TIMESTAMPTZ,
    depose_par UUID NOT NULL,
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT brs_recours_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT brs_recours_dossier_fk FOREIGN KEY (etablissement_id, dossier_id)
        REFERENCES public.brs_dossier (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT brs_recours_remplacant_fk FOREIGN KEY (etablissement_id, dossier_remplacant_id)
        REFERENCES public.brs_dossier (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT brs_recours_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT brs_recours_decision_ck CHECK (
        (statut = 'depose' AND decide_par IS NULL AND decide_le IS NULL AND dossier_remplacant_id IS NULL)
        OR (statut = 'accepte' AND decide_par IS NOT NULL AND decide_le IS NOT NULL AND dossier_remplacant_id IS NOT NULL)
        OR (statut = 'rejete' AND decide_par IS NOT NULL AND decide_le IS NOT NULL AND dossier_remplacant_id IS NULL)
    )
);
CREATE UNIQUE INDEX IF NOT EXISTS brs_recours_ouvert_uq ON public.brs_recours (etablissement_id, dossier_id) WHERE statut = 'depose';
CREATE UNIQUE INDEX IF NOT EXISTS brs_recours_remplacant_uq ON public.brs_recours (etablissement_id, dossier_remplacant_id) WHERE dossier_remplacant_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS brs_recours_eleve_idx ON public.brs_recours (etablissement_id, eleve_id);

CREATE OR REPLACE FUNCTION public.brs_recours_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'brs_recours : un recours ne s''efface pas' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'INSERT' THEN
        IF (SELECT statut FROM public.brs_dossier WHERE etablissement_id = NEW.etablissement_id AND id = NEW.dossier_id) IS DISTINCT FROM 'refusee' THEN
            RAISE EXCEPTION 'brs_recours : un recours porte sur un dossier refusé' USING ERRCODE = '23514';
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.dossier_id IS DISTINCT FROM OLD.dossier_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id
       OR NEW.nature IS DISTINCT FROM OLD.nature OR NEW.motif_code IS DISTINCT FROM OLD.motif_code
       OR NEW.depose_par IS DISTINCT FROM OLD.depose_par OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'brs_recours : le dossier, la nature et le motif d''un recours ne changent pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.statut <> 'depose' THEN
        RAISE EXCEPTION 'brs_recours : un recours décidé ne change plus' USING ERRCODE = '23514';
    END IF;
    IF NEW.version <> OLD.version + 1 THEN
        RAISE EXCEPTION 'brs_recours : la version monte d''un cran' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS brs_recours_garde ON public.brs_recours;
CREATE TRIGGER brs_recours_garde BEFORE INSERT OR UPDATE OR DELETE ON public.brs_recours
    FOR EACH ROW EXECUTE FUNCTION public.brs_recours_garde();

SELECT ent_rls_poser(ARRAY['brs_prime', 'brs_recours']);
