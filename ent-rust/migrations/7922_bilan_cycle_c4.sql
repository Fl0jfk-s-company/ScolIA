-- Socle 22, lot C4 : le bilan de fin de cycle devient un acte : avis de l'équipe, « non évaluable » motivé, arrêt, visa du
-- chef d'établissement, prise de connaissance par les responsables, réouverture avec historique. Additif sur le modèle B.

ALTER TABLE public.ent_bilan_cycle ADD COLUMN IF NOT EXISTS version_no INTEGER NOT NULL DEFAULT 1;
ALTER TABLE public.ent_bilan_cycle ADD COLUMN IF NOT EXISTS vise_par_user_id UUID;
ALTER TABLE public.ent_bilan_cycle ADD COLUMN IF NOT EXISTS vise_le TIMESTAMPTZ;
ALTER TABLE public.ent_bilan_cycle DROP CONSTRAINT IF EXISTS ent_bilan_cycle_statut_chk;
ALTER TABLE public.ent_bilan_cycle ADD CONSTRAINT ent_bilan_cycle_statut_chk CHECK (statut IN ('brouillon', 'valide', 'vise'));

ALTER TABLE public.ent_bilan_cycle_composante ALTER COLUMN niveau DROP NOT NULL;
ALTER TABLE public.ent_bilan_cycle_composante ADD COLUMN IF NOT EXISTS non_evaluable BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE public.ent_bilan_cycle_composante DROP CONSTRAINT IF EXISTS ent_bilan_composante_valeur_chk;
ALTER TABLE public.ent_bilan_cycle_composante ADD CONSTRAINT ent_bilan_composante_valeur_chk CHECK ((niveau IS NOT NULL) <> non_evaluable);

CREATE TABLE IF NOT EXISTS public.ent_bilan_cycle_avis (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    bilan_id UUID NOT NULL REFERENCES public.ent_bilan_cycle (id) ON DELETE CASCADE,
    composante TEXT NOT NULL,
    auteur_user_id UUID NOT NULL,
    niveau_suggere SMALLINT CHECK (niveau_suggere BETWEEN 1 AND 4),
    texte TEXT NOT NULL DEFAULT '' CHECK (length(texte) <= 300),
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (bilan_id, composante, auteur_user_id)
);

-- Ce que disait le bilan avant sa réouverture.
CREATE TABLE IF NOT EXISTS public.ent_bilan_cycle_version (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    bilan_id UUID NOT NULL REFERENCES public.ent_bilan_cycle (id) ON DELETE CASCADE,
    version_no INTEGER NOT NULL,
    statut TEXT NOT NULL,
    contenu TEXT NOT NULL,
    motif TEXT NOT NULL CHECK (length(motif) BETWEEN 3 AND 500),
    rouvert_par UUID NOT NULL,
    rouvert_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (bilan_id, version_no)
);

CREATE TABLE IF NOT EXISTS public.ent_bilan_cycle_connaissance (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    bilan_id UUID NOT NULL REFERENCES public.ent_bilan_cycle (id) ON DELETE CASCADE,
    version_no INTEGER NOT NULL,
    -- Compte du responsable (en ligne) ; NULL pour un retour papier.
    user_id UUID,
    signataire TEXT CHECK (signataire IS NULL OR length(btrim(signataire)) BETWEEN 1 AND 120),
    mode TEXT NOT NULL CHECK (mode IN ('en_ligne', 'papier')),
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    saisi_par UUID,
    CONSTRAINT ent_bilan_cycle_connaissance_chk CHECK ((mode = 'en_ligne') = (user_id IS NOT NULL) AND (mode = 'papier') = (signataire IS NOT NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_bilan_cycle_connaissance_uq
    ON public.ent_bilan_cycle_connaissance (etablissement_id, bilan_id, version_no, user_id) WHERE user_id IS NOT NULL;

SELECT public.ent_rls_poser(ARRAY['ent_bilan_cycle_avis', 'ent_bilan_cycle_version', 'ent_bilan_cycle_connaissance']);

-- Un bilan visé ne se modifie plus : la seule sortie est une nouvelle version (réouverture).
CREATE OR REPLACE FUNCTION public.ent_bilan_cycle_vise_fige() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    -- Rapprochement de deux fiches du même élève : seul le rattachement change, l'acte reste tel qu'il a été visé.
    IF TG_OP = 'UPDATE' AND to_jsonb(NEW) - 'eleve_id' - 'updated_at' = to_jsonb(OLD) - 'eleve_id' - 'updated_at' THEN
        RETURN NEW;
    END IF;
    IF OLD.statut = 'vise' AND NOT (TG_OP = 'UPDATE' AND NEW.version_no > OLD.version_no) THEN
        RAISE EXCEPTION 'bilan de cycle visé : il faut le rouvrir' USING ERRCODE = '23514';
    END IF;
    RETURN CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END;
END;
$$;
DROP TRIGGER IF EXISTS ent_bilan_cycle_vise_fige_trg ON public.ent_bilan_cycle;
CREATE TRIGGER ent_bilan_cycle_vise_fige_trg BEFORE UPDATE OR DELETE ON public.ent_bilan_cycle
    FOR EACH ROW EXECUTE FUNCTION public.ent_bilan_cycle_vise_fige();

CREATE OR REPLACE FUNCTION public.ent_bilan_cycle_composante_fige() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF EXISTS (SELECT 1 FROM public.ent_bilan_cycle b
                WHERE b.id = CASE WHEN TG_OP = 'DELETE' THEN OLD.bilan_id ELSE NEW.bilan_id END AND b.statut = 'vise') THEN
        RAISE EXCEPTION 'bilan de cycle visé : il faut le rouvrir' USING ERRCODE = '23514';
    END IF;
    RETURN CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END;
END;
$$;
DROP TRIGGER IF EXISTS ent_bilan_cycle_composante_fige_trg ON public.ent_bilan_cycle_composante;
CREATE TRIGGER ent_bilan_cycle_composante_fige_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_bilan_cycle_composante
    FOR EACH ROW EXECUTE FUNCTION public.ent_bilan_cycle_composante_fige();
