-- 3022 — Socle 51 (post-bac et apprentissage), lot PBA2 : unités post-bac (section de BTS, CPGE, UFA, CFA), modèle d'apprentissage
-- PAR UNITÉ (M1 : UFA adossée à un CFA partenaire ; M2 : l'établissement est CFA), CFA partenaires, sous-publics d'une unité
-- (groupes d'apprentis ou de scolaires) et périodisation (semestres ou trimestres) par unité et par année
-- (`docs/socles/51_POST_BAC_APPRENTISSAGE.md` §6, §25 ; PBA-100, PBA-101, PBA-106, PBA-107 ; R-PBA1).
-- Le socle 50 (EC1, unités d'une école) n'est pas encore versé : l'unité post-bac est donc portée ici par une table propre,
-- que EC1 pourra référencer. Les contrats (PBA7) peuvent désormais citer leur unité (`unite_id`, nullable : les contrats déjà
-- écrits n'en ont pas). Aucune colonne JSON ni tableau. Additive et rejouable ; les fonctions fixent leur `search_path`.

CREATE UNIQUE INDEX IF NOT EXISTS ent_groupe_id_etab_pba2_uq ON public.ent_groupe (id, etablissement_id);

CREATE TABLE IF NOT EXISTS public.ent_cfa_partenaire (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    raison_sociale TEXT NOT NULL CHECK (char_length(btrim(raison_sociale)) BETWEEN 1 AND 200),
    siret TEXT NOT NULL CHECK (siret ~ '^[0-9]{14}$'),
    uai TEXT CHECK (uai IS NULL OR uai ~ '^[0-9]{7}[A-Z]$'),
    contact_nom TEXT CHECK (contact_nom IS NULL OR char_length(btrim(contact_nom)) BETWEEN 1 AND 120),
    contact_courriel TEXT CHECK (contact_courriel IS NULL OR (char_length(contact_courriel) <= 200 AND contact_courriel ~ '^[^@[:space:]]+@[^@[:space:]]+\.[^@[:space:]]+$')),
    archive_le TIMESTAMPTZ,
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cfa_partenaire_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cfa_partenaire_siret_uq UNIQUE (etablissement_id, siret)
);

CREATE TABLE IF NOT EXISTS public.ent_postbac_unite (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    nature TEXT NOT NULL CHECK (nature IN ('section_bts', 'cpge', 'ufa', 'cfa')),
    code TEXT NOT NULL CHECK (code ~ '^[A-Z0-9][A-Z0-9_-]{0,29}$'),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 160),
    formation_code TEXT CHECK (formation_code IS NULL OR char_length(btrim(formation_code)) BETWEEN 1 AND 40),
    -- Le modèle d'apprentissage est porté par l'unité (R-PBA1) : une UFA est en M1, un CFA en M2, une section (BTS, CPGE) n'a
    -- de modèle que si elle accueille des apprentis.
    modele TEXT CHECK (modele IS NULL OR modele IN ('m1_ufa', 'm2_cfa')),
    cfa_partenaire_id UUID,
    convention_objet_id UUID,
    numero_declaration_activite TEXT CHECK (numero_declaration_activite IS NULL OR numero_declaration_activite ~ '^[0-9]{11}$'),
    du DATE NOT NULL,
    au DATE,
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_postbac_unite_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_postbac_unite_code_uq UNIQUE (etablissement_id, code),
    CONSTRAINT ent_postbac_unite_bornes_chk CHECK (au IS NULL OR au > du),
    CONSTRAINT ent_postbac_unite_modele_chk CHECK (
        (nature = 'ufa' AND modele = 'm1_ufa') OR (nature = 'cfa' AND modele = 'm2_cfa') OR nature IN ('section_bts', 'cpge')
    ),
    -- Un CFA partenaire n'a de sens qu'en M1 ; une convention n'existe qu'avec lui ; le numéro de déclaration d'activité est celui
    -- de l'établissement CFA (M2).
    CONSTRAINT ent_postbac_unite_m1_chk CHECK (
        (modele = 'm1_ufa' OR (cfa_partenaire_id IS NULL AND convention_objet_id IS NULL))
        AND (modele = 'm2_cfa' OR numero_declaration_activite IS NULL)
    ),
    CONSTRAINT ent_postbac_unite_cfa_fk FOREIGN KEY (etablissement_id, cfa_partenaire_id)
        REFERENCES public.ent_cfa_partenaire (etablissement_id, id) ON DELETE RESTRICT
);

-- Journal en ajout seul des changements d'une unité (création, modèle, CFA partenaire, convention, fermeture).
CREATE TABLE IF NOT EXISTS public.ent_postbac_unite_journal (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    unite_id UUID NOT NULL,
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    acteur_user_id UUID,
    action TEXT NOT NULL CHECK (action IN ('creee', 'modele', 'cfa_partenaire', 'convention', 'declaration_activite', 'fermee')),
    detail TEXT CHECK (detail IS NULL OR char_length(detail) <= 300),
    CONSTRAINT ent_postbac_unite_journal_unite_fk FOREIGN KEY (etablissement_id, unite_id)
        REFERENCES public.ent_postbac_unite (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_postbac_unite_journal_idx ON public.ent_postbac_unite_journal (etablissement_id, unite_id, le);

CREATE OR REPLACE FUNCTION public.ent_trg_postbac_unite_journal_ajout_seul() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION '% est en ajout seul (% interdit)', TG_TABLE_NAME, TG_OP;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_postbac_unite_journal_ajout_seul ON public.ent_postbac_unite_journal;
CREATE TRIGGER ent_postbac_unite_journal_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_postbac_unite_journal
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_postbac_unite_journal_ajout_seul();

-- Sous-publics : un groupe appartient à une seule unité ; sa nature dit s'il rassemble des apprentis ou des scolaires.
CREATE TABLE IF NOT EXISTS public.ent_postbac_sous_public (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    unite_id UUID NOT NULL,
    groupe_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('apprentis', 'scolaires', 'mixte')),
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_postbac_sous_public_groupe_uq UNIQUE (etablissement_id, groupe_id),
    CONSTRAINT ent_postbac_sous_public_unite_fk FOREIGN KEY (etablissement_id, unite_id)
        REFERENCES public.ent_postbac_unite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_postbac_sous_public_groupe_fk FOREIGN KEY (groupe_id, etablissement_id)
        REFERENCES public.ent_groupe (id, etablissement_id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_postbac_sous_public_unite_idx ON public.ent_postbac_sous_public (etablissement_id, unite_id);

-- Périodisation d'une unité pour une année : semestres (BTS, CPGE) ou trimestres.
CREATE TABLE IF NOT EXISTS public.ent_postbac_periodisation (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    unite_id UUID NOT NULL,
    annee_id UUID NOT NULL REFERENCES public.ent_annee_scolaire (id),
    mode TEXT NOT NULL CHECK (mode IN ('semestres', 'trimestres')),
    decide_par_user_id UUID NOT NULL,
    decide_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (unite_id, annee_id),
    CONSTRAINT ent_postbac_periodisation_unite_fk FOREIGN KEY (etablissement_id, unite_id)
        REFERENCES public.ent_postbac_unite (etablissement_id, id) ON DELETE RESTRICT
);

-- Le contrat d'apprentissage peut désormais citer son unité (PBA7 l'avait laissée de côté).
ALTER TABLE public.ent_apprentissage_contrat ADD COLUMN IF NOT EXISTS unite_id UUID;
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_apprentissage_contrat_unite_fk') THEN
        ALTER TABLE public.ent_apprentissage_contrat ADD CONSTRAINT ent_apprentissage_contrat_unite_fk
            FOREIGN KEY (etablissement_id, unite_id) REFERENCES public.ent_postbac_unite (etablissement_id, id) ON DELETE RESTRICT;
    END IF;
END
$$;

SELECT ent_rls_poser(ARRAY['ent_cfa_partenaire', 'ent_postbac_unite', 'ent_postbac_unite_journal', 'ent_postbac_sous_public', 'ent_postbac_periodisation']);
