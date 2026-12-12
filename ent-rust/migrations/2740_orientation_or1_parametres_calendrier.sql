-- 2740 — Socle 37 (orientation), lot OR1 : paramètres de l'année, calendrier daté et sourcé, types d'activités.
-- Réf. : docs/socles/37_ORIENTATION.md §19.1 (ORI-103, ORI-105, ORI-399), §23, §25.3 (S37-01, S37-02, S37-04), R-OR2, R-OR8, R-OR32.
-- Migration ADDITIVE et REJOUABLE (E8) ; aucune migration existante modifiée. Aucune colonne JSON, aucun tableau, aucun BYTEA (E5, E10).
-- E1 : etablissement_id NOT NULL ; E2 : clés composées ; E6 : cree_le, modifie_le, version ; E13 : RLS standard (ent_rls_poser).
--
-- Écart assumé avec §28.6 : le mode « doublon » (R-OR32, ORI-399) est une colonne de `ori_parametre_annee` (une campagne par
-- année et par établissement), et non une table `ori_campagne_mode` : la réserve 2754 reste libre.

CREATE TABLE IF NOT EXISTS public.ori_parametre_annee (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    -- S37-01 / R-OR8 : préréglage de 4 demi-journées par niveau, modifiable.
    demi_journees_prevues_defaut SMALLINT NOT NULL DEFAULT 4 CHECK (demi_journees_prevues_defaut BETWEEN 0 AND 40),
    -- S37-04 : dates de contrôle des « sans solution » (1er juillet, 1er septembre) ; NULL = non fixée.
    date_controle_sans_solution DATE,
    date_cloture_suivi DATE,
    -- R-OR32 / ORI-399 : tenue « en doublon » d'un autre logiciel ; aucun envoi aux familles sans décision de la direction.
    mode_campagne TEXT NOT NULL DEFAULT 'doublon' CHECK (mode_campagne IN ('reel', 'doublon')),
    mode_decide_par UUID,
    mode_decide_le TIMESTAMPTZ,
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    modifie_par UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ori_parametre_annee_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ori_parametre_annee_uq UNIQUE (etablissement_id, annee_id),
    CONSTRAINT ori_parametre_annee_annee_fk FOREIGN KEY (annee_id, etablissement_id)
        REFERENCES public.ent_annee_scolaire (id, etablissement_id) ON DELETE RESTRICT,
    CONSTRAINT ori_parametre_annee_suivi_ck CHECK (
        date_controle_sans_solution IS NULL OR date_cloture_suivi IS NULL OR date_cloture_suivi >= date_controle_sans_solution)
);

-- Une date nationale ou académique : paramètre daté et sourcé (R-OR2), jamais une constante. `a_verifier` : la date vient
-- d'une reprise de l'année précédente ou d'un texte non relu (calendrier 2027 non trouvé au 2026-11-11).
CREATE TABLE IF NOT EXISTS public.ori_calendrier_date (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN (
        'affelnet_famille_debut', 'affelnet_famille_fin', 'affelnet_etab_debut', 'affelnet_etab_fin',
        'affelnet_resultats', 'affelnet_tour2_debut', 'affelnet_tour2_fin', 'inscription_accueil_limite',
        'psup_voeux_debut', 'psup_voeux_fin', 'psup_confirmation_fin', 'fiche_avenir_limite',
        'fiche_avenir_consultable', 'psup_admission_debut', 'psup_admission_fin', 'psup_complementaire_fin',
        'rencontres_debut', 'rencontres_fin')),
    le DATE NOT NULL,
    heure TIME,
    source TEXT NOT NULL CHECK (char_length(btrim(source)) BETWEEN 1 AND 300 AND source !~ '[\r\n]'),
    a_verifier BOOLEAN NOT NULL DEFAULT true,
    modifie_par UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ori_calendrier_date_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ori_calendrier_date_uq UNIQUE (etablissement_id, annee_id, nature),
    CONSTRAINT ori_calendrier_date_annee_fk FOREIGN KEY (annee_id, etablissement_id)
        REFERENCES public.ent_annee_scolaire (id, etablissement_id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ori_calendrier_date_annee_idx ON public.ori_calendrier_date (etablissement_id, annee_id, le);

-- Types d'activités (S37-02 : dix types préréglés, données de l'établissement). Un type n'est jamais supprimé : il s'archive.
CREATE TABLE IF NOT EXISTS public.ori_type_activite (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    code TEXT NOT NULL CHECK (code ~ '^[a-z][a-z0-9_]{1,39}$'),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120 AND libelle !~ '[\r\n]'),
    compte_demi_journee BOOLEAN NOT NULL DEFAULT true,
    ordre SMALLINT NOT NULL DEFAULT 0 CHECK (ordre BETWEEN 0 AND 999),
    archive_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ori_type_activite_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ori_type_activite_code_uq UNIQUE (etablissement_id, code)
);

CREATE OR REPLACE FUNCTION public.ori_sans_suppression() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION '% : suppression interdite (archivez)', TG_TABLE_NAME USING ERRCODE = '23514';
END;
$$;
DROP TRIGGER IF EXISTS ori_type_activite_sans_suppression ON public.ori_type_activite;
CREATE TRIGGER ori_type_activite_sans_suppression BEFORE DELETE ON public.ori_type_activite
    FOR EACH ROW EXECUTE FUNCTION public.ori_sans_suppression();

SELECT ent_rls_poser(ARRAY['ori_parametre_annee', 'ori_calendrier_date', 'ori_type_activite']);
