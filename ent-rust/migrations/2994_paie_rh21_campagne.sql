-- 2994 — Socle 49 (paie), lot RH21 : veille annuelle (`docs/socles/49_PAIE.md` §30, RHP-300, RHP-301, RK-RH3).
-- Campagne de fin d'année : une étape faite est mémorisée avec sa preuve, en ajout seul ; notes de version réglementaires
-- rédigées par une personne et signées par une autre. Aucune valeur réglementaire ici (R-RH53). Aucune colonne JSON ni
-- tableau (D-036). Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_paie_campagne_etape (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    -- Année dont la campagne prépare le 1er janvier.
    annee INT NOT NULL CHECK (annee BETWEEN 2026 AND 2100),
    code TEXT NOT NULL CHECK (code IN (
        'parametres_nationaux', 'norme_dsn', 'avenants_epnl', 'jeu_reference', 'notes_version', 'revue_externe')),
    faite_le DATE NOT NULL,
    faite_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    preuve_note TEXT NOT NULL CHECK (char_length(btrim(preuve_note)) BETWEEN 3 AND 300),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_paie_campagne_etape_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_paie_campagne_etape_uq UNIQUE (etablissement_id, annee, code)
);

DROP TRIGGER IF EXISTS ent_paie_campagne_etape_ajout_seul ON public.ent_paie_campagne_etape;
CREATE TRIGGER ent_paie_campagne_etape_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_paie_campagne_etape
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul();
DROP TRIGGER IF EXISTS ent_paie_campagne_etape_sans_truncate ON public.ent_paie_campagne_etape;
CREATE TRIGGER ent_paie_campagne_etape_sans_truncate BEFORE TRUNCATE ON public.ent_paie_campagne_etape
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul();

CREATE TABLE IF NOT EXISTS public.ent_paie_note_version (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee INT NOT NULL CHECK (annee BETWEEN 2026 AND 2100),
    titre TEXT NOT NULL CHECK (char_length(btrim(titre)) BETWEEN 5 AND 120),
    contenu TEXT NOT NULL CHECK (char_length(btrim(contenu)) BETWEEN 10 AND 2000),
    redige_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    redige_le TIMESTAMPTZ NOT NULL,
    signe_par_user_id UUID REFERENCES public.ent_user (id),
    signe_le TIMESTAMPTZ,
    CONSTRAINT ent_paie_note_version_etab_id_uq UNIQUE (etablissement_id, id),
    -- Double regard (R-RH53) : la note est signée par une autre personne que son rédacteur.
    CONSTRAINT ent_paie_note_version_signature_chk CHECK (
        (signe_par_user_id IS NULL) = (signe_le IS NULL)
        AND (signe_par_user_id IS NULL OR signe_par_user_id <> redige_par_user_id))
);
CREATE INDEX IF NOT EXISTS ent_paie_note_version_annee_idx ON public.ent_paie_note_version (etablissement_id, annee, redige_le);

CREATE OR REPLACE FUNCTION public.ent_trg_paie_note_version_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'note de version : suppression interdite';
    END IF;
    -- Seule la signature s'ajoute, une fois ; le texte ne change jamais.
    IF OLD.signe_le IS NOT NULL
       OR NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.annee IS DISTINCT FROM OLD.annee OR NEW.titre IS DISTINCT FROM OLD.titre
       OR NEW.contenu IS DISTINCT FROM OLD.contenu OR NEW.redige_par_user_id IS DISTINCT FROM OLD.redige_par_user_id
       OR NEW.redige_le IS DISTINCT FROM OLD.redige_le THEN
        RAISE EXCEPTION 'note de version : texte figé (seule la signature s''ajoute, une fois)';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

DROP TRIGGER IF EXISTS ent_paie_note_version_garde ON public.ent_paie_note_version;
CREATE TRIGGER ent_paie_note_version_garde BEFORE UPDATE OR DELETE ON public.ent_paie_note_version
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_paie_note_version_garde();

SELECT ent_rls_poser(ARRAY['ent_paie_campagne_etape', 'ent_paie_note_version']);
