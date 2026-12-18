-- 2988 — Socle 49 (paie), lot RH4a : période de paie, rubriques de variable, variables collectées de façon idempotente
-- (`docs/socles/49_PAIE.md` §11 ; RHP-161 à 164, 169, 175 ; R-RH15, R-RH17). Quantités en MILLIÈMES entiers (heures ou jours),
-- montants en CENTIMES entiers. Aucune colonne JSON ni tableau (D-036). Additive et rejouable. RLS posée ici.
-- Une variable s'ANNULE, elle ne se supprime jamais ; un fait tardif (période déjà arrêtée) devient une variable de
-- RÉGULARISATION de la période ouverte suivante.

SELECT public.ent_rh_journal_autoriser('periode_ouverte,variables_importees,variable_validee,variable_annulee');

-- ───────────────────────── 1. Période de paie : un mois par employeur ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_rh_periode (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    employeur_id UUID NOT NULL,
    mois DATE NOT NULL CHECK (EXTRACT(DAY FROM mois) = 1),
    etat TEXT NOT NULL DEFAULT 'ouverte' CHECK (etat IN ('ouverte', 'arretee')),
    ouverte_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    ouverte_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    arretee_le TIMESTAMPTZ,
    arretee_par_user_id UUID REFERENCES public.ent_user (id),
    CONSTRAINT ent_rh_periode_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_periode_mois_uq UNIQUE (etablissement_id, employeur_id, mois),
    CONSTRAINT ent_rh_periode_employeur_fk FOREIGN KEY (etablissement_id, employeur_id)
        REFERENCES public.ent_rh_employeur (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_periode_arret_chk CHECK ((etat = 'arretee') = (arretee_le IS NOT NULL AND arretee_par_user_id IS NOT NULL))
);

-- ───────────────────────── 2. Rubriques de variable (par établissement) ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_rh_rubrique (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    code TEXT NOT NULL CHECK (code ~ '^[a-z][a-z0-9_]{1,59}$'),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 100),
    -- Nature du fait : détermine la source et l'unité.
    origine TEXT NOT NULL CHECK (origine IN ('absence', 'heure', 'mission', 'avantage', 'prime', 'retenue', 'transport', 'entree_sortie', 'manuelle')),
    unite TEXT NOT NULL CHECK (unite IN ('heure', 'jour', 'centimes')),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_rubrique_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_rubrique_code_uq UNIQUE (etablissement_id, code)
);

-- ───────────────────────── 3. Décision de la direction (prime, indemnité) ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_rh_decision (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    salarie_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('prime', 'indemnite')),
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes BETWEEN 1 AND 100000000),
    motif TEXT NOT NULL CHECK (char_length(btrim(motif)) BETWEEN 3 AND 200),
    decide_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    decide_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_decision_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_decision_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT
);
DROP TRIGGER IF EXISTS ent_rh_decision_ajout_seul ON public.ent_rh_decision;
CREATE TRIGGER ent_rh_decision_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_rh_decision
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul();
DROP TRIGGER IF EXISTS ent_rh_decision_sans_truncate ON public.ent_rh_decision;
CREATE TRIGGER ent_rh_decision_sans_truncate BEFORE TRUNCATE ON public.ent_rh_decision
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_trg_rh_journal_ajout_seul();

-- ───────────────────────── 4. Variables du mois ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_rh_variable (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    periode_id UUID NOT NULL,
    salarie_id UUID NOT NULL,
    rubrique_id UUID NOT NULL,
    -- Millièmes d'heure ou de jour, ou centimes selon l'unité de la rubrique ; signée pour une régularisation.
    quantite BIGINT NOT NULL CHECK (quantite <> 0 AND abs(quantite) <= 1000000000),
    -- Mois du fait (premier jour) : différent du mois de la période pour une régularisation (R-RH15).
    mois_fait DATE NOT NULL CHECK (EXTRACT(DAY FROM mois_fait) = 1),
    source_type TEXT NOT NULL CHECK (source_type IN ('absp_element', 'rh_heure', 'decision', 'manuelle')),
    source_id UUID,
    source_version INTEGER NOT NULL DEFAULT 1 CHECK (source_version >= 1),
    decision_id UUID,
    motif TEXT CHECK (motif IS NULL OR char_length(btrim(motif)) BETWEEN 3 AND 200),
    etat TEXT NOT NULL DEFAULT 'brouillon' CHECK (etat IN ('brouillon', 'validee', 'annulee')),
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rh_variable_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rh_variable_periode_fk FOREIGN KEY (etablissement_id, periode_id)
        REFERENCES public.ent_rh_periode (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_variable_salarie_fk FOREIGN KEY (etablissement_id, salarie_id)
        REFERENCES public.ent_rh_salarie (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_variable_rubrique_fk FOREIGN KEY (etablissement_id, rubrique_id)
        REFERENCES public.ent_rh_rubrique (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_variable_decision_fk FOREIGN KEY (etablissement_id, decision_id)
        REFERENCES public.ent_rh_decision (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_rh_variable_source_chk CHECK ((source_type IN ('absp_element', 'rh_heure')) = (source_id IS NOT NULL))
);
-- Idempotence (R-RH14) : un fait, une version, une rubrique → une variable.
CREATE UNIQUE INDEX IF NOT EXISTS ent_rh_variable_fait_uq
    ON public.ent_rh_variable (etablissement_id, source_type, source_id, source_version, rubrique_id) WHERE source_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS ent_rh_variable_periode_idx ON public.ent_rh_variable (etablissement_id, periode_id, salarie_id);

-- Annuler, jamais supprimer. Le contenu ne se réécrit pas : seules les transitions brouillon → validee, brouillon/validee → annulee.
CREATE OR REPLACE FUNCTION public.ent_trg_rh_variable_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_rh_variable : une variable s''annule, elle ne se supprime pas';
    END IF;
    -- Période arrêtée : plus aucune modification (RHP-178), au niveau de la base.
    IF EXISTS (SELECT 1 FROM public.ent_rh_periode p WHERE p.etablissement_id = OLD.etablissement_id
                  AND p.id = OLD.periode_id AND p.etat = 'arretee') THEN
        RAISE EXCEPTION 'ent_rh_variable : la période est arrêtée, ses variables sont figées';
    END IF;
    IF NEW.id <> OLD.id OR NEW.etablissement_id <> OLD.etablissement_id OR NEW.periode_id <> OLD.periode_id
       OR NEW.salarie_id <> OLD.salarie_id OR NEW.rubrique_id <> OLD.rubrique_id OR NEW.quantite <> OLD.quantite
       OR NEW.mois_fait <> OLD.mois_fait OR NEW.source_type <> OLD.source_type
       OR NEW.source_id IS DISTINCT FROM OLD.source_id OR NEW.source_version <> OLD.source_version
       OR NEW.decision_id IS DISTINCT FROM OLD.decision_id THEN
        RAISE EXCEPTION 'ent_rh_variable : contenu immuable';
    END IF;
    IF NOT (OLD.etat = NEW.etat OR (OLD.etat = 'brouillon' AND NEW.etat IN ('validee', 'annulee'))
            OR (OLD.etat = 'validee' AND NEW.etat = 'annulee')) THEN
        RAISE EXCEPTION 'ent_rh_variable : transition % -> % interdite', OLD.etat, NEW.etat;
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_rh_variable_garde ON public.ent_rh_variable;
CREATE TRIGGER ent_rh_variable_garde BEFORE UPDATE OR DELETE ON public.ent_rh_variable
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_variable_garde();

CREATE OR REPLACE FUNCTION public.ent_trg_rh_variable_insert_garde() RETURNS trigger AS $$
BEGIN
    IF EXISTS (SELECT 1 FROM public.ent_rh_periode p WHERE p.etablissement_id = NEW.etablissement_id
                  AND p.id = NEW.periode_id AND p.etat = 'arretee') THEN
        RAISE EXCEPTION 'ent_rh_variable : la période est arrêtée, on n''y ajoute plus de variable';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_rh_variable_insert_garde ON public.ent_rh_variable;
CREATE TRIGGER ent_rh_variable_insert_garde BEFORE INSERT ON public.ent_rh_variable
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_rh_variable_insert_garde();

SELECT ent_rls_poser(ARRAY['ent_rh_periode', 'ent_rh_rubrique', 'ent_rh_decision', 'ent_rh_variable']);
