-- 2974 — Socle 48 (comptabilité), lot CG10 : immobilisations linéaires, subventions, fonds dédiés (`48_COMPTABILITE.md` §15, §26, §36).
-- Un bien en valeur (coût, mise en service, durée linéaire, comptes d'immobilisation et d'amortissement du plan livré), son
-- amortissement par exercice (une dotation proposée = une écriture en brouillard par le moteur, idempotente), les subventions
-- (fonctionnement ou investissement), leur quote-part virée au résultat et les fonds dédiés d'une subvention de fonctionnement.
-- Aucune donnée nominative. Additive et rejouable.

CREATE TABLE IF NOT EXISTS public.ent_cg_subvention (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    numero TEXT NOT NULL CHECK (numero ~ '^S[0-9]{6}$'),
    objet TEXT NOT NULL CHECK (length(btrim(objet)) BETWEEN 1 AND 200),
    nature TEXT NOT NULL CHECK (nature IN ('fonctionnement', 'investissement')),
    publique BOOLEAN NOT NULL DEFAULT false,
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0 AND montant_centimes <= 100000000000),
    notifiee_le DATE NOT NULL,
    financeur_tiers_id UUID,
    recue_centimes BIGINT NOT NULL DEFAULT 0 CHECK (recue_centimes >= 0),
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_subvention_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_subvention_numero_uq UNIQUE (etablissement_id, entite_id, numero),
    CONSTRAINT ent_cg_subvention_recue_chk CHECK (recue_centimes <= montant_centimes),
    CONSTRAINT ent_cg_subvention_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_subvention_tiers_fk FOREIGN KEY (etablissement_id, financeur_tiers_id)
        REFERENCES public.ent_cg_tiers (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_cg_immobilisation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entite_id UUID NOT NULL,
    numero TEXT NOT NULL CHECK (numero ~ '^I[0-9]{6}$'),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 160),
    categorie TEXT NOT NULL CHECK (categorie IN ('logiciel', 'construction', 'materiel', 'informatique', 'mobilier')),
    compte_immobilisation_id UUID NOT NULL,
    compte_amortissement_id UUID NOT NULL,
    mise_en_service DATE NOT NULL,
    cout_centimes BIGINT NOT NULL CHECK (cout_centimes > 0 AND cout_centimes <= 100000000000),
    mode TEXT NOT NULL CHECK (mode IN ('lineaire', 'non_amorti')),
    duree_mois INTEGER CHECK (duree_mois IS NULL OR duree_mois BETWEEN 1 AND 600),
    section_id UUID,
    facture_ref TEXT CHECK (facture_ref IS NULL OR length(btrim(facture_ref)) BETWEEN 1 AND 120),
    -- Fiche du bien du socle 44 (sans clé étrangère : le 44 peut ne pas être activé).
    bien_id UUID,
    subvention_id UUID,
    sortie_le DATE,
    sortie_motif TEXT CHECK (sortie_motif IS NULL OR sortie_motif IN ('cession', 'rebut', 'perte', 'don')),
    prix_cession_centimes BIGINT CHECK (prix_cession_centimes IS NULL OR prix_cession_centimes >= 0),
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_immobilisation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_cg_immobilisation_numero_uq UNIQUE (etablissement_id, entite_id, numero),
    CONSTRAINT ent_cg_immobilisation_mode_chk CHECK ((mode = 'lineaire') = (duree_mois IS NOT NULL)),
    CONSTRAINT ent_cg_immobilisation_sortie_chk CHECK (
        (sortie_le IS NULL) = (sortie_motif IS NULL) AND (sortie_le IS NULL OR sortie_le >= mise_en_service)
        AND (prix_cession_centimes IS NULL OR sortie_motif = 'cession')),
    CONSTRAINT ent_cg_immobilisation_entite_fk FOREIGN KEY (etablissement_id, entite_id)
        REFERENCES public.ent_cg_entite (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_immobilisation_compte_immo_fk FOREIGN KEY (etablissement_id, compte_immobilisation_id)
        REFERENCES public.ent_cg_compte (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_immobilisation_compte_amort_fk FOREIGN KEY (etablissement_id, compte_amortissement_id)
        REFERENCES public.ent_cg_compte (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_immobilisation_section_fk FOREIGN KEY (etablissement_id, section_id)
        REFERENCES public.ent_cg_section (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_immobilisation_subvention_fk FOREIGN KEY (etablissement_id, subvention_id)
        REFERENCES public.ent_cg_subvention (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_cg_amortissement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    immobilisation_id UUID NOT NULL,
    exercice_id UUID NOT NULL,
    dotation_centimes BIGINT NOT NULL CHECK (dotation_centimes > 0),
    -- Vide seulement pour une dotation annulée dont l'écriture en brouillard a été supprimée.
    ecriture_id UUID,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    annule_le TIMESTAMPTZ,
    annule_par_user_id UUID REFERENCES public.ent_user (id),
    annulation_motif TEXT,
    CONSTRAINT ent_cg_amortissement_annulation_chk CHECK (
        (annule_le IS NULL) = (annule_par_user_id IS NULL) AND (annule_le IS NULL) = (annulation_motif IS NULL)
        AND (annule_le IS NOT NULL OR ecriture_id IS NOT NULL)),
    CONSTRAINT ent_cg_amortissement_immo_fk FOREIGN KEY (etablissement_id, immobilisation_id)
        REFERENCES public.ent_cg_immobilisation (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_amortissement_exercice_fk FOREIGN KEY (etablissement_id, exercice_id)
        REFERENCES public.ent_cg_exercice (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_amortissement_ecriture_fk FOREIGN KEY (etablissement_id, ecriture_id)
        REFERENCES public.ent_cg_ecriture (etablissement_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS public.ent_cg_subvention_reprise (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    subvention_id UUID NOT NULL,
    exercice_id UUID NOT NULL,
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0),
    ecriture_id UUID,
    cree_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    annule_le TIMESTAMPTZ,
    annule_par_user_id UUID REFERENCES public.ent_user (id),
    annulation_motif TEXT,
    CONSTRAINT ent_cg_subvention_reprise_annulation_chk CHECK (
        (annule_le IS NULL) = (annule_par_user_id IS NULL) AND (annule_le IS NULL) = (annulation_motif IS NULL)
        AND (annule_le IS NOT NULL OR ecriture_id IS NOT NULL)),
    CONSTRAINT ent_cg_subvention_reprise_sub_fk FOREIGN KEY (etablissement_id, subvention_id)
        REFERENCES public.ent_cg_subvention (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_subvention_reprise_exercice_fk FOREIGN KEY (etablissement_id, exercice_id)
        REFERENCES public.ent_cg_exercice (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_subvention_reprise_ecriture_fk FOREIGN KEY (etablissement_id, ecriture_id)
        REFERENCES public.ent_cg_ecriture (etablissement_id, id) ON DELETE RESTRICT
);

-- Une seule dotation (ou quote-part) en vigueur par exercice ; les annulées restent en trace.
CREATE UNIQUE INDEX IF NOT EXISTS ent_cg_amortissement_uq
    ON public.ent_cg_amortissement (etablissement_id, immobilisation_id, exercice_id) WHERE annule_le IS NULL;
CREATE UNIQUE INDEX IF NOT EXISTS ent_cg_subvention_reprise_uq
    ON public.ent_cg_subvention_reprise (etablissement_id, subvention_id, exercice_id) WHERE annule_le IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_cg_fonds_dedie (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    subvention_id UUID NOT NULL,
    exercice_id UUID NOT NULL,
    report_centimes BIGINT NOT NULL CHECK (report_centimes >= 0),
    maj_par_user_id UUID NOT NULL REFERENCES public.ent_user (id),
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_cg_fonds_dedie_uq UNIQUE (etablissement_id, subvention_id, exercice_id),
    CONSTRAINT ent_cg_fonds_dedie_sub_fk FOREIGN KEY (etablissement_id, subvention_id)
        REFERENCES public.ent_cg_subvention (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_cg_fonds_dedie_exercice_fk FOREIGN KEY (etablissement_id, exercice_id)
        REFERENCES public.ent_cg_exercice (etablissement_id, id) ON DELETE RESTRICT
);

-- Gardes de l'immobilisation : comptes de classe 2 (bien) et 28 (amortissement) de la même entité ; une fois une dotation proposée,
-- les éléments du plan ne changent plus ; la sortie s'enregistre une fois ; un bien ne se supprime pas.
CREATE OR REPLACE FUNCTION public.ent_trg_cg_immobilisation_garde() RETURNS trigger AS $$
DECLARE
    v_i RECORD;
    v_a RECORD;
    v_s RECORD;
    v_nb BIGINT;
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'immobilisation : un bien ne se supprime pas (sortie)';
    END IF;
    IF TG_OP = 'INSERT' THEN
        SELECT c.numero, c.entite_id INTO v_i FROM public.ent_cg_compte c
         WHERE c.etablissement_id = NEW.etablissement_id AND c.id = NEW.compte_immobilisation_id;
        SELECT c.numero, c.entite_id INTO v_a FROM public.ent_cg_compte c
         WHERE c.etablissement_id = NEW.etablissement_id AND c.id = NEW.compte_amortissement_id;
        IF v_i.numero !~ '^2[0-7]' OR v_a.numero NOT LIKE '28%' THEN
            RAISE EXCEPTION 'immobilisation : compte de bien (classe 2) et compte d''amortissement (28) attendus';
        END IF;
        IF v_i.entite_id <> NEW.entite_id OR v_a.entite_id <> NEW.entite_id THEN
            RAISE EXCEPTION 'immobilisation : compte d''une autre entité';
        END IF;
        IF NEW.sortie_le IS NOT NULL THEN
            RAISE EXCEPTION 'immobilisation : un bien naît en service';
        END IF;
        IF NEW.subvention_id IS NOT NULL THEN
            SELECT s.nature, s.entite_id INTO v_s FROM public.ent_cg_subvention s
             WHERE s.etablissement_id = NEW.etablissement_id AND s.id = NEW.subvention_id;
            IF v_s.nature IS DISTINCT FROM 'investissement' OR v_s.entite_id <> NEW.entite_id THEN
                RAISE EXCEPTION 'immobilisation : seule une subvention d''investissement de l''entité finance un bien';
            END IF;
        END IF;
        RETURN NEW;
    END IF;
    IF NEW.numero <> OLD.numero OR NEW.entite_id <> OLD.entite_id OR NEW.cree_par_user_id <> OLD.cree_par_user_id THEN
        RAISE EXCEPTION 'immobilisation : numéro et entité ne changent pas';
    END IF;
    SELECT count(*) INTO v_nb FROM public.ent_cg_amortissement a
     WHERE a.etablissement_id = OLD.etablissement_id AND a.immobilisation_id = OLD.id AND a.annule_le IS NULL;
    IF v_nb > 0 AND (NEW.cout_centimes <> OLD.cout_centimes OR NEW.mise_en_service <> OLD.mise_en_service OR NEW.mode <> OLD.mode
        OR NEW.duree_mois IS DISTINCT FROM OLD.duree_mois OR NEW.compte_immobilisation_id <> OLD.compte_immobilisation_id
        OR NEW.compte_amortissement_id <> OLD.compte_amortissement_id OR NEW.subvention_id IS DISTINCT FROM OLD.subvention_id) THEN
        RAISE EXCEPTION 'immobilisation : plan figé par une dotation déjà proposée';
    END IF;
    IF OLD.sortie_le IS NOT NULL AND (NEW.sortie_le IS DISTINCT FROM OLD.sortie_le OR NEW.sortie_motif IS DISTINCT FROM OLD.sortie_motif
        OR NEW.prix_cession_centimes IS DISTINCT FROM OLD.prix_cession_centimes) THEN
        RAISE EXCEPTION 'immobilisation : sortie déjà enregistrée';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_immobilisation_garde ON public.ent_cg_immobilisation;
CREATE TRIGGER ent_cg_immobilisation_garde BEFORE INSERT OR UPDATE OR DELETE ON public.ent_cg_immobilisation
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_immobilisation_garde();

-- Dotations et quotes-parts : ajout seul, sauf leur annulation, une fois, avec motif et auteur ; le reste de la ligne ne change pas
-- (l'écriture liée ne peut qu'être détachée, quand le brouillard est supprimé).
CREATE OR REPLACE FUNCTION public.ent_trg_cg_annulable() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'UPDATE' THEN
        IF OLD.annule_le IS NULL AND NEW.annule_le IS NOT NULL
           AND (NEW.ecriture_id IS NULL OR NEW.ecriture_id = OLD.ecriture_id)
           AND (to_jsonb(NEW) - ARRAY['annule_le', 'annule_par_user_id', 'annulation_motif', 'ecriture_id'])
             = (to_jsonb(OLD) - ARRAY['annule_le', 'annule_par_user_id', 'annulation_motif', 'ecriture_id']) THEN
            RETURN NEW;
        END IF;
    END IF;
    RAISE EXCEPTION '% : ajout seul', TG_TABLE_NAME;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_amortissement_ajout_seul ON public.ent_cg_amortissement;
CREATE TRIGGER ent_cg_amortissement_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_amortissement
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_annulable();
DROP TRIGGER IF EXISTS ent_cg_subvention_reprise_ajout_seul ON public.ent_cg_subvention_reprise;
CREATE TRIGGER ent_cg_subvention_reprise_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_cg_subvention_reprise
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_annulable();

-- Subvention : le montant ne descend pas sous le reçu ; pas de suppression ; fonds dédiés seulement pour le fonctionnement.
CREATE OR REPLACE FUNCTION public.ent_trg_cg_subvention_garde() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'subvention : une subvention ne se supprime pas';
    END IF;
    IF NEW.nature <> OLD.nature OR NEW.numero <> OLD.numero OR NEW.montant_centimes <> OLD.montant_centimes THEN
        RAISE EXCEPTION 'subvention : nature, numéro et montant ne changent pas';
    END IF;
    IF NEW.recue_centimes < OLD.recue_centimes THEN
        RAISE EXCEPTION 'subvention : le reçu ne diminue pas';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_subvention_garde ON public.ent_cg_subvention;
CREATE TRIGGER ent_cg_subvention_garde BEFORE UPDATE OR DELETE ON public.ent_cg_subvention
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_subvention_garde();

CREATE OR REPLACE FUNCTION public.ent_trg_cg_fonds_dedie_garde() RETURNS trigger AS $$
DECLARE
    v_s RECORD;
BEGIN
    SELECT s.nature, s.montant_centimes INTO v_s FROM public.ent_cg_subvention s
     WHERE s.etablissement_id = NEW.etablissement_id AND s.id = NEW.subvention_id;
    IF v_s.nature IS DISTINCT FROM 'fonctionnement' THEN
        RAISE EXCEPTION 'fonds dédiés : subvention de fonctionnement seulement';
    END IF;
    IF NEW.report_centimes > v_s.montant_centimes THEN
        RAISE EXCEPTION 'fonds dédiés : le report dépasse le montant de la subvention';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;
DROP TRIGGER IF EXISTS ent_cg_fonds_dedie_garde ON public.ent_cg_fonds_dedie;
CREATE TRIGGER ent_cg_fonds_dedie_garde BEFORE INSERT OR UPDATE ON public.ent_cg_fonds_dedie
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_cg_fonds_dedie_garde();

SELECT ent_rls_poser(ARRAY['ent_cg_subvention', 'ent_cg_immobilisation', 'ent_cg_amortissement', 'ent_cg_subvention_reprise',
                           'ent_cg_fonds_dedie']);

-- Gestes de l'immobilisation : ajoutés à la liste fermée du journal, sans retirer ceux que d'autres lots y ont posés (la liste
-- courante est relue dans la contrainte, puis complétée).
DO $$
DECLARE
    v_def TEXT;
    v_actions TEXT[];
BEGIN
    SELECT pg_get_constraintdef(c.oid) INTO v_def FROM pg_constraint c
     WHERE c.conrelid = 'public.ent_cg_geste'::regclass AND c.conname = 'ent_cg_geste_action_check';
    SELECT COALESCE(array_agg(DISTINCT m[1]), ARRAY[]::TEXT[]) INTO v_actions
      FROM regexp_matches(COALESCE(v_def, ''), '([a-z][a-z0-9]*_[a-z_0-9]+)', 'g') AS m;
    v_actions := v_actions || ARRAY['immobilisation_creee', 'immobilisation_sortie', 'dotations_proposees', 'subvention_creee',
                                    'subvention_recue', 'fonds_dedie_pose', 'immobilisation_corrigee', 'dotation_annulee'];
    ALTER TABLE public.ent_cg_geste DROP CONSTRAINT IF EXISTS ent_cg_geste_action_check;
    EXECUTE format('ALTER TABLE public.ent_cg_geste ADD CONSTRAINT ent_cg_geste_action_check CHECK (action = ANY (%L::text[]))',
                   (SELECT array_agg(DISTINCT a) FROM unnest(v_actions) AS a));
END
$$;
