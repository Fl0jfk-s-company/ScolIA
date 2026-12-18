-- 3024 — Socle 51 (post-bac et apprentissage), lot PBA4, première moitié : CPGE, convention avec l'université et inscription
-- parallèle de chaque étudiant (`docs/socles/51_POST_BAC_APPRENTISSAGE.md` §10, §20.3 ; PBA-130 à PBA-132 ; R-PBA22, R-PBA23, RP-12).
-- Toutes les tables portent une unité de nature `cpge` (déclencheur, la nature ne se vérifie pas par une clé étrangère).
-- Aucune colonne JSON ni tableau (D-036). Additive et rejouable ; les fonctions fixent leur `search_path`.

CREATE EXTENSION IF NOT EXISTS btree_gist;

-- Une ligne ne se rattache qu'à une unité CPGE (nature contrôlée en base) : fonction commune aux tables du lot.
CREATE OR REPLACE FUNCTION public.ent_trg_cpge_unite_nature() RETURNS trigger AS $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM public.ent_postbac_unite u
                   WHERE u.id = NEW.unite_id AND u.etablissement_id = NEW.etablissement_id AND u.nature = 'cpge') THEN
        RAISE EXCEPTION 'l''unité % n''est pas une CPGE de cet établissement', NEW.unite_id USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

-- Convention avec l'université : pièce (socle 7, référence souple), dates ; deux conventions d'une même unité ne se chevauchent pas.
CREATE TABLE IF NOT EXISTS public.ent_cpge_convention_universite (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    unite_id UUID NOT NULL,
    universite_libelle TEXT NOT NULL CHECK (char_length(btrim(universite_libelle)) BETWEEN 1 AND 200),
    universite_uai TEXT CHECK (universite_uai IS NULL OR universite_uai ~ '^[0-9]{7}[A-Z]$'),
    du DATE NOT NULL,
    au DATE,
    objet_id UUID,
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cpge_convention_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cpge_convention_bornes_chk CHECK (au IS NULL OR au > du),
    CONSTRAINT ent_cpge_convention_unite_fk FOREIGN KEY (etablissement_id, unite_id)
        REFERENCES public.ent_postbac_unite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cpge_convention_chevauche_xc EXCLUDE USING gist (
        etablissement_id WITH =, unite_id WITH =, daterange(du, COALESCE(au, 'infinity'::date), '[)') WITH &&)
);
DROP TRIGGER IF EXISTS ent_cpge_convention_nature ON public.ent_cpge_convention_universite;
CREATE TRIGGER ent_cpge_convention_nature BEFORE INSERT OR UPDATE OF unite_id ON public.ent_cpge_convention_universite
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cpge_unite_nature();

-- Inscription parallèle d'un étudiant : une par étudiant et par année. `inscrit_le` vide = déclarée mais non confirmée
-- (c'est ce qui déclenche l'alerte de fin décembre). Le numéro étudiant est facultatif ; l'attestation CVEC est une pièce (R-PBA22).
CREATE TABLE IF NOT EXISTS public.ent_cpge_inscription_parallele (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL REFERENCES public.ent_eleve (id),
    annee_id UUID NOT NULL REFERENCES public.ent_annee_scolaire (id),
    convention_id UUID NOT NULL,
    inscrit_le DATE,
    numero_etudiant TEXT CHECK (numero_etudiant IS NULL OR numero_etudiant ~ '^[A-Za-z0-9]{4,20}$'),
    attestation_cvec_objet_id UUID,
    declare_par_user_id UUID NOT NULL,
    declare_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cpge_inscription_uq UNIQUE (etablissement_id, eleve_id, annee_id),
    CONSTRAINT ent_cpge_inscription_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cpge_inscription_convention_fk FOREIGN KEY (etablissement_id, convention_id)
        REFERENCES public.ent_cpge_convention_universite (etablissement_id, id) ON DELETE RESTRICT
);

-- Journal en ajout seul des changements d'une inscription parallèle.
CREATE TABLE IF NOT EXISTS public.ent_cpge_inscription_journal (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    inscription_id UUID NOT NULL,
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    acteur_user_id UUID,
    action TEXT NOT NULL CHECK (action IN ('declaree', 'confirmee', 'attestation', 'numero')),
    CONSTRAINT ent_cpge_inscription_journal_fk FOREIGN KEY (etablissement_id, inscription_id)
        REFERENCES public.ent_cpge_inscription_parallele (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_cpge_inscription_journal_idx ON public.ent_cpge_inscription_journal (etablissement_id, inscription_id, le);

CREATE OR REPLACE FUNCTION public.ent_trg_cpge_ajout_seul() RETURNS trigger AS $$
BEGIN
    RAISE EXCEPTION '% est en ajout seul (% interdit)', TG_TABLE_NAME, TG_OP;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cpge_inscription_journal_ajout_seul ON public.ent_cpge_inscription_journal;
CREATE TRIGGER ent_cpge_inscription_journal_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cpge_inscription_journal
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cpge_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_cpge_convention_universite', 'ent_cpge_inscription_parallele', 'ent_cpge_inscription_journal']);
