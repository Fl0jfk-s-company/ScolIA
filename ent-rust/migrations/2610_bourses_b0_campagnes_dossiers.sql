-- 2610 — Socle 26, lot B0 : campagnes et dossiers de bourse (`docs/socles/26_BOURSES.md` §4 à §6). Additive et rejouable ; RLS posée.
--
-- - `brs_campagne` : une campagne par année scolaire (ouverte, puis close). Une campagne close n'accepte plus de nouveau dossier.
-- - `brs_dossier` : une demande de bourse (nationale) pour un élève dans une campagne. Au plus un dossier actif par élève et par
--   campagne. Statuts : demande, instruction, accordee, refusee, annulee. Refusée et annulée sont définitives. Une décision
--   d'accord porte l'échelon, le montant annuel et le mode de versement ; une décision de refus ou une annulation porte un motif.
-- - `brs_dossier_historique` : un état par version, en ajout seul. Aucune suppression.

CREATE TABLE IF NOT EXISTS public.brs_campagne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_scolaire TEXT NOT NULL CHECK (annee_scolaire ~ '^[0-9]{4}-[0-9]{4}$'),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120 AND libelle !~ '[\r\n]'),
    ouverture DATE NOT NULL,
    cloture_prevue DATE NOT NULL,
    close_le TIMESTAMPTZ,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT brs_campagne_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT brs_campagne_annee_uq UNIQUE (etablissement_id, annee_scolaire),
    CONSTRAINT brs_campagne_dates_ck CHECK (cloture_prevue >= ouverture)
);

CREATE TABLE IF NOT EXISTS public.brs_dossier (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    statut TEXT NOT NULL DEFAULT 'demande' CHECK (statut IN ('demande', 'instruction', 'accordee', 'refusee', 'annulee')),
    echelon SMALLINT CHECK (echelon IS NULL OR echelon BETWEEN 1 AND 6),
    montant_annuel_centimes BIGINT CHECK (montant_annuel_centimes IS NULL OR montant_annuel_centimes BETWEEN 1 AND 500000),
    mode_versement TEXT CHECK (mode_versement IS NULL OR mode_versement IN ('deduction', 'famille')),
    motif TEXT CHECK (motif IS NULL OR (char_length(btrim(motif)) BETWEEN 1 AND 300 AND motif !~ '[\r\n]')),
    reference_externe TEXT CHECK (reference_externe IS NULL OR (char_length(reference_externe) BETWEEN 1 AND 80 AND reference_externe !~ '[\r\n]')),
    decide_par UUID,
    decide_le TIMESTAMPTZ,
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    saisi_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT brs_dossier_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT brs_dossier_campagne_fk FOREIGN KEY (etablissement_id, campagne_id)
        REFERENCES public.brs_campagne (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT brs_dossier_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    -- L'accord porte tout ce qu'il faut pour déduire ou verser ; les autres statuts ne portent aucune somme.
    CONSTRAINT brs_dossier_accord_ck CHECK (
        (statut = 'accordee' AND echelon IS NOT NULL AND montant_annuel_centimes IS NOT NULL AND mode_versement IS NOT NULL
            AND decide_par IS NOT NULL AND decide_le IS NOT NULL)
        OR (statut IN ('demande', 'instruction') AND montant_annuel_centimes IS NULL AND mode_versement IS NULL AND decide_par IS NULL)
        OR (statut IN ('refusee', 'annulee') AND montant_annuel_centimes IS NULL AND mode_versement IS NULL AND motif IS NOT NULL)
    )
);
CREATE UNIQUE INDEX IF NOT EXISTS brs_dossier_actif_uq
    ON public.brs_dossier (etablissement_id, campagne_id, eleve_id) WHERE statut <> 'annulee';
CREATE INDEX IF NOT EXISTS brs_dossier_eleve_idx ON public.brs_dossier (etablissement_id, eleve_id);
CREATE INDEX IF NOT EXISTS brs_dossier_campagne_idx ON public.brs_dossier (etablissement_id, campagne_id, statut);

CREATE TABLE IF NOT EXISTS public.brs_dossier_historique (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    dossier_id UUID NOT NULL,
    version INTEGER NOT NULL,
    geste TEXT NOT NULL CHECK (geste IN ('demande', 'instruction', 'accord', 'refus', 'annulation')),
    statut TEXT NOT NULL,
    echelon SMALLINT,
    montant_annuel_centimes BIGINT,
    mode_versement TEXT,
    motif TEXT,
    auteur_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT brs_dossier_historique_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT brs_dossier_historique_version_uq UNIQUE (etablissement_id, dossier_id, version),
    CONSTRAINT brs_dossier_historique_fk FOREIGN KEY (etablissement_id, dossier_id)
        REFERENCES public.brs_dossier (etablissement_id, id) ON DELETE RESTRICT
);

CREATE OR REPLACE FUNCTION public.brs_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION '% : journal en ajout seul (modification et suppression interdites)', TG_TABLE_NAME USING ERRCODE = '42501';
END;
$$;
DROP TRIGGER IF EXISTS brs_dossier_historique_garde ON public.brs_dossier_historique;
CREATE TRIGGER brs_dossier_historique_garde BEFORE UPDATE OR DELETE ON public.brs_dossier_historique
    FOR EACH ROW EXECUTE FUNCTION public.brs_ajout_seul();

-- Une campagne ne s'efface pas ; l'année ne change pas ; une campagne close ne se rouvre pas.
CREATE OR REPLACE FUNCTION public.brs_campagne_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'brs_campagne : une campagne ne s''efface pas' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.annee_scolaire IS DISTINCT FROM OLD.annee_scolaire OR NEW.cree_par IS DISTINCT FROM OLD.cree_par
       OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'brs_campagne : l''année d''une campagne ne change pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.close_le IS NOT NULL AND NEW.close_le IS DISTINCT FROM OLD.close_le THEN
        RAISE EXCEPTION 'brs_campagne : une campagne close ne se rouvre pas' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS brs_campagne_garde ON public.brs_campagne;
CREATE TRIGGER brs_campagne_garde BEFORE UPDATE OR DELETE ON public.brs_campagne
    FOR EACH ROW EXECUTE FUNCTION public.brs_campagne_garde();

-- Un dossier ne s'efface jamais ; l'élève et la campagne sont figés ; refusé et annulé sont définitifs ; un dossier accordé ne
-- peut plus qu'être annulé ; la version monte d'un cran à chaque modification.
CREATE OR REPLACE FUNCTION public.brs_dossier_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'brs_dossier : un dossier ne s''efface pas (annulez-le avec un motif)' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id OR NEW.campagne_id IS DISTINCT FROM OLD.campagne_id
       OR NEW.saisi_par IS DISTINCT FROM OLD.saisi_par OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'brs_dossier : l''élève et la campagne d''un dossier ne changent pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.statut IN ('refusee', 'annulee') THEN
        RAISE EXCEPTION 'brs_dossier : un dossier refusé ou annulé ne change plus' USING ERRCODE = '23514';
    END IF;
    IF OLD.statut = 'accordee' AND NEW.statut <> 'annulee' THEN
        RAISE EXCEPTION 'brs_dossier : un dossier accordé ne peut qu''être annulé' USING ERRCODE = '23514';
    END IF;
    IF NEW.version <> OLD.version + 1 THEN
        RAISE EXCEPTION 'brs_dossier : la version monte d''un cran à chaque modification' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS brs_dossier_garde ON public.brs_dossier;
CREATE TRIGGER brs_dossier_garde BEFORE UPDATE OR DELETE ON public.brs_dossier
    FOR EACH ROW EXECUTE FUNCTION public.brs_dossier_garde();

SELECT ent_rls_poser(ARRAY['brs_campagne', 'brs_dossier', 'brs_dossier_historique']);
