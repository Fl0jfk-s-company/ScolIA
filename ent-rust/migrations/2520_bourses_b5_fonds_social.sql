-- 2520 — Socle 26, lot B5 : fonds social et fonds des cantines (commission, décision pseudonymisée, plafond annuel).
-- Additive et rejouable ; RLS posée. Numéro dans la plage 2520–2539 réservée au socle 26.
--
-- - `brs_fonds` : un fonds par établissement, année scolaire et nature (`social` ou `cantine`), avec un plafond annuel en centimes.
-- - `brs_fonds_demande` : une demande d'aide pour un élève. Elle porte une **référence opaque** (`FS-…`) : la commission ne lit que
--   cette référence, jamais l'identité. Le fonds des cantines ne finance que la restauration.
--   Statuts : deposee, commission, accordee, refusee, annulee. Accordée, refusée et annulée sont définitives.
-- - Le **plafond annuel** est tenu par la base : la somme des aides accordées d'un fonds ne dépasse jamais son plafond
--   (verrou sur la ligne du fonds, donc sûr en concurrence).
-- - `brs_fonds_historique` : un état par version, en ajout seul.

CREATE TABLE IF NOT EXISTS public.brs_fonds (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_scolaire TEXT NOT NULL CHECK (annee_scolaire ~ '^[0-9]{4}-[0-9]{4}$'),
    nature TEXT NOT NULL CHECK (nature IN ('social', 'cantine')),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120 AND libelle !~ '[\r\n]'),
    plafond_annuel_centimes BIGINT NOT NULL CHECK (plafond_annuel_centimes BETWEEN 1 AND 100000000),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT brs_fonds_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT brs_fonds_nature_uq UNIQUE (etablissement_id, annee_scolaire, nature)
);

CREATE TABLE IF NOT EXISTS public.brs_fonds_demande (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fonds_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    reference TEXT NOT NULL CHECK (reference ~ '^FS-[0-9A-F]{10}$'),
    statut TEXT NOT NULL DEFAULT 'deposee' CHECK (statut IN ('deposee', 'commission', 'accordee', 'refusee', 'annulee')),
    cible TEXT NOT NULL CHECK (cible IN ('restauration', 'internat', 'scolarite', 'voyage', 'autre')),
    montant_demande_centimes BIGINT NOT NULL CHECK (montant_demande_centimes BETWEEN 1 AND 5000000),
    montant_accorde_centimes BIGINT CHECK (montant_accorde_centimes IS NULL OR montant_accorde_centimes BETWEEN 1 AND 5000000),
    motif_code TEXT CHECK (motif_code IS NULL OR motif_code IN
        ('situation_familiale', 'ressources_insuffisantes', 'plafond_du_fonds', 'hors_conditions', 'pieces_manquantes', 'doublon', 'erreur_de_saisie', 'autre')),
    decide_par UUID,
    decide_le TIMESTAMPTZ,
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    saisi_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT brs_fonds_demande_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT brs_fonds_demande_ref_uq UNIQUE (etablissement_id, reference),
    CONSTRAINT brs_fonds_demande_fonds_fk FOREIGN KEY (etablissement_id, fonds_id)
        REFERENCES public.brs_fonds (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT brs_fonds_demande_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT brs_fonds_demande_decision_ck CHECK (
        (statut IN ('deposee', 'commission') AND montant_accorde_centimes IS NULL AND decide_par IS NULL AND motif_code IS NULL)
        OR (statut = 'accordee' AND montant_accorde_centimes IS NOT NULL AND montant_accorde_centimes <= montant_demande_centimes
            AND decide_par IS NOT NULL AND decide_le IS NOT NULL)
        OR (statut IN ('refusee', 'annulee') AND montant_accorde_centimes IS NULL AND motif_code IS NOT NULL)
    )
);
-- Une seule demande en attente par élève et par fonds.
CREATE UNIQUE INDEX IF NOT EXISTS brs_fonds_demande_attente_uq
    ON public.brs_fonds_demande (etablissement_id, fonds_id, eleve_id) WHERE statut IN ('deposee', 'commission');
CREATE INDEX IF NOT EXISTS brs_fonds_demande_fonds_idx ON public.brs_fonds_demande (etablissement_id, fonds_id, statut);
CREATE INDEX IF NOT EXISTS brs_fonds_demande_eleve_idx ON public.brs_fonds_demande (etablissement_id, eleve_id);

CREATE TABLE IF NOT EXISTS public.brs_fonds_historique (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    demande_id UUID NOT NULL,
    version INTEGER NOT NULL,
    geste TEXT NOT NULL CHECK (geste IN ('depot', 'commission', 'accord', 'refus', 'annulation')),
    statut TEXT NOT NULL,
    montant_accorde_centimes BIGINT,
    motif_code TEXT,
    auteur_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT brs_fonds_historique_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT brs_fonds_historique_version_uq UNIQUE (etablissement_id, demande_id, version),
    CONSTRAINT brs_fonds_historique_fk FOREIGN KEY (etablissement_id, demande_id)
        REFERENCES public.brs_fonds_demande (etablissement_id, id) ON DELETE RESTRICT
);
DROP TRIGGER IF EXISTS brs_fonds_historique_garde ON public.brs_fonds_historique;
CREATE TRIGGER brs_fonds_historique_garde BEFORE UPDATE OR DELETE ON public.brs_fonds_historique
    FOR EACH ROW EXECUTE FUNCTION public.brs_ajout_seul();

-- Un fonds ne s'efface pas ; son année et sa nature ne changent pas ; son plafond ne descend jamais sous le total déjà accordé.
CREATE OR REPLACE FUNCTION public.brs_fonds_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    engage BIGINT;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'brs_fonds : un fonds ne s''efface pas' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.annee_scolaire IS DISTINCT FROM OLD.annee_scolaire OR NEW.nature IS DISTINCT FROM OLD.nature
       OR NEW.cree_par IS DISTINCT FROM OLD.cree_par OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'brs_fonds : l''année et la nature d''un fonds ne changent pas' USING ERRCODE = '23514';
    END IF;
    SELECT COALESCE(SUM(montant_accorde_centimes), 0) INTO engage
      FROM public.brs_fonds_demande WHERE etablissement_id = NEW.etablissement_id AND fonds_id = NEW.id AND statut = 'accordee';
    IF NEW.plafond_annuel_centimes < engage THEN
        RAISE EXCEPTION 'brs_fonds : le plafond ne peut pas descendre sous les aides déjà accordées' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS brs_fonds_garde ON public.brs_fonds;
CREATE TRIGGER brs_fonds_garde BEFORE UPDATE OR DELETE ON public.brs_fonds
    FOR EACH ROW EXECUTE FUNCTION public.brs_fonds_garde();

-- Une demande ne s'efface jamais ; élève, fonds et référence sont figés ; accordée, refusée et annulée sont définitives ;
-- la version monte d'un cran ; le fonds des cantines ne finance que la restauration ; le total accordé tient sous le plafond.
CREATE OR REPLACE FUNCTION public.brs_fonds_demande_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    f RECORD;
    engage BIGINT;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'brs_fonds_demande : une demande ne s''efface pas (annulez-la avec un motif)' USING ERRCODE = '23514';
    END IF;
    IF TG_OP = 'UPDATE' THEN
        IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
           OR NEW.fonds_id IS DISTINCT FROM OLD.fonds_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id
           OR NEW.reference IS DISTINCT FROM OLD.reference OR NEW.cible IS DISTINCT FROM OLD.cible
           OR NEW.montant_demande_centimes IS DISTINCT FROM OLD.montant_demande_centimes
           OR NEW.saisi_par IS DISTINCT FROM OLD.saisi_par OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
            RAISE EXCEPTION 'brs_fonds_demande : l''élève, le fonds, la référence et la demande ne changent pas' USING ERRCODE = '23514';
        END IF;
        IF OLD.statut IN ('accordee', 'refusee', 'annulee') THEN
            RAISE EXCEPTION 'brs_fonds_demande : une demande décidée ne change plus' USING ERRCODE = '23514';
        END IF;
        IF NEW.version <> OLD.version + 1 THEN
            RAISE EXCEPTION 'brs_fonds_demande : la version monte d''un cran à chaque modification' USING ERRCODE = '23514';
        END IF;
    END IF;
    -- Le verrou de la ligne du fonds sérialise les accords concurrents d'un même fonds.
    SELECT nature, plafond_annuel_centimes INTO f FROM public.brs_fonds
     WHERE etablissement_id = NEW.etablissement_id AND id = NEW.fonds_id FOR UPDATE;
    IF f.nature = 'cantine' AND NEW.cible <> 'restauration' THEN
        RAISE EXCEPTION 'brs_fonds_demande : le fonds des cantines ne finance que la restauration' USING ERRCODE = '23514';
    END IF;
    IF NEW.statut = 'accordee' THEN
        SELECT COALESCE(SUM(montant_accorde_centimes), 0) INTO engage
          FROM public.brs_fonds_demande
         WHERE etablissement_id = NEW.etablissement_id AND fonds_id = NEW.fonds_id AND statut = 'accordee' AND id <> NEW.id;
        IF engage + NEW.montant_accorde_centimes > f.plafond_annuel_centimes THEN
            RAISE EXCEPTION 'brs_fonds_demande : le plafond annuel du fonds serait dépassé' USING ERRCODE = '23514';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS brs_fonds_demande_garde ON public.brs_fonds_demande;
CREATE TRIGGER brs_fonds_demande_garde BEFORE INSERT OR UPDATE OR DELETE ON public.brs_fonds_demande
    FOR EACH ROW EXECUTE FUNCTION public.brs_fonds_demande_garde();

SELECT ent_rls_poser(ARRAY['brs_fonds', 'brs_fonds_demande', 'brs_fonds_historique']);
