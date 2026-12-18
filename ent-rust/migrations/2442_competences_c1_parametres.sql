-- 2442 — Socle 22, lot C1 : paramètres de l'année par niveau (`22_COMPETENCES.md` §21, CMP-111, CMP-112, R-C4).
-- Mode (avec notes, sans notes, les deux), échelle de positionnement et méthode de synthèse, choisis par l'établissement
-- pour une année et un niveau. `fige_le` est posé au premier arrêt des notes de l'année (lot C3) : une fois posé, plus rien
-- ne change (R-C4). Additive et rejouable ; RLS posée.

-- Clé composée vers le niveau (la table du socle 5 n'avait que sa clé simple).
CREATE UNIQUE INDEX IF NOT EXISTS ent_niveau_etab_id_uq ON public.ent_niveau (etablissement_id, id);

CREATE TABLE IF NOT EXISTS public.cmp_parametre_annee (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    niveau_id UUID NOT NULL,
    mode TEXT NOT NULL DEFAULT 'notes' CHECK (mode IN ('notes', 'positionnements', 'les_deux')),
    echelle_code TEXT NOT NULL DEFAULT 'maitrise' CHECK (echelle_code IN ('maitrise', 'atteinte')),
    methode_synthese TEXT NOT NULL DEFAULT 'plus_recent' CHECK (methode_synthese IN ('plus_recent', 'meilleur')),
    seuil_elements SMALLINT NOT NULL DEFAULT 2 CHECK (seuil_elements BETWEEN 1 AND 10),
    ouverture_bilan_jours SMALLINT NOT NULL DEFAULT 30 CHECK (ouverture_bilan_jours BETWEEN 0 AND 120),
    fige_le TIMESTAMPTZ,
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    modifie_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cmp_parametre_annee_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cmp_parametre_annee_uq UNIQUE (etablissement_id, annee_id, niveau_id),
    CONSTRAINT cmp_parametre_annee_annee_fk FOREIGN KEY (etablissement_id, annee_id)
        REFERENCES public.ent_annee_scolaire (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT cmp_parametre_annee_niveau_fk FOREIGN KEY (etablissement_id, niveau_id)
        REFERENCES public.ent_niveau (etablissement_id, id) ON DELETE RESTRICT
);

-- Journal des changements (ajout seul) : qui a réglé quoi, avec l'ancienne valeur.
CREATE TABLE IF NOT EXISTS public.cmp_parametre_annee_journal (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    parametre_id UUID NOT NULL,
    version INTEGER NOT NULL,
    mode TEXT NOT NULL,
    echelle_code TEXT NOT NULL,
    methode_synthese TEXT NOT NULL,
    seuil_elements SMALLINT NOT NULL,
    ouverture_bilan_jours SMALLINT NOT NULL,
    auteur_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT cmp_parametre_annee_journal_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT cmp_parametre_annee_journal_param_fk FOREIGN KEY (etablissement_id, parametre_id)
        REFERENCES public.cmp_parametre_annee (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS cmp_parametre_annee_journal_idx
    ON public.cmp_parametre_annee_journal (etablissement_id, parametre_id, version);

CREATE OR REPLACE FUNCTION public.cmp_parametre_annee_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'cmp_parametre_annee : un paramètre ne s''efface pas' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.annee_id IS DISTINCT FROM OLD.annee_id OR NEW.niveau_id IS DISTINCT FROM OLD.niveau_id
       OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'cmp_parametre_annee : l''année et le niveau d''un paramètre ne changent pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.fige_le IS NOT NULL THEN
        RAISE EXCEPTION 'cmp_parametre_annee : paramètres figés pour l''année (R-C4)' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS cmp_parametre_annee_garde ON public.cmp_parametre_annee;
CREATE TRIGGER cmp_parametre_annee_garde BEFORE UPDATE OR DELETE ON public.cmp_parametre_annee
    FOR EACH ROW EXECUTE FUNCTION public.cmp_parametre_annee_garde();

CREATE OR REPLACE FUNCTION public.cmp_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION '% : journal en ajout seul (modification et suppression interdites)', TG_TABLE_NAME USING ERRCODE = '42501';
END;
$$;
DROP TRIGGER IF EXISTS cmp_parametre_annee_journal_garde ON public.cmp_parametre_annee_journal;
CREATE TRIGGER cmp_parametre_annee_journal_garde BEFORE UPDATE OR DELETE ON public.cmp_parametre_annee_journal
    FOR EACH ROW EXECUTE FUNCTION public.cmp_ajout_seul();

SELECT ent_rls_poser(ARRAY['cmp_parametre_annee', 'cmp_parametre_annee_journal']);
