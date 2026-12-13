-- 2744 — Socle 37 (orientation), lot OR3 : entretiens d'orientation, rencontres obligatoires de 3e et de 2de, faits partagés par la psychologue.
-- Réf. : docs/socles/37_ORIENTATION.md §8, §19.3, §23, R-OR9, R-OR20, R-OR21. Additive et rejouable (E8). E1, E2, E6, E13 comme 2740.
-- Écarts assumés : `rendez_vous_id` (agenda, socle 19) et la transmission de la demande à la psychologue (socle 36) sont des colonnes
-- sans clé étrangère : ces socles ne sont pas encore reliés. Les comptes rendus sont minimaux (1500 et 800 caractères).

CREATE TABLE IF NOT EXISTS public.ori_entretien (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('orientation', 'rencontre_obligatoire', 'projet_motive', 'reorientation')),
    etat TEXT NOT NULL DEFAULT 'demande' CHECK (etat IN ('demande', 'fixe', 'tenu', 'annule')),
    motif TEXT CHECK (motif IS NULL OR (char_length(btrim(motif)) BETWEEN 1 AND 400 AND motif !~ '[\r\n]')),
    avec_psy BOOLEAN NOT NULL DEFAULT false,
    demande_par UUID,
    prevu_le TIMESTAMPTZ,
    rendez_vous_id UUID,
    tenu_le TIMESTAMPTZ,
    auteur_personne_id UUID,
    points_abordes TEXT CHECK (points_abordes IS NULL OR char_length(points_abordes) <= 1500),
    suites TEXT CHECK (suites IS NULL OR char_length(suites) <= 800),
    suites_publiees_le TIMESTAMPTZ,
    motif_annulation TEXT CHECK (motif_annulation IS NULL OR (char_length(btrim(motif_annulation)) BETWEEN 1 AND 300 AND motif_annulation !~ '[\r\n]')),
    version INTEGER NOT NULL DEFAULT 1 CHECK (version >= 1),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ori_entretien_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ori_entretien_annee_fk FOREIGN KEY (annee_id, etablissement_id)
        REFERENCES public.ent_annee_scolaire (id, etablissement_id) ON DELETE RESTRICT,
    CONSTRAINT ori_entretien_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ori_entretien_auteur_fk FOREIGN KEY (etablissement_id, auteur_personne_id)
        REFERENCES public.ent_personne (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ori_entretien_tenu_ck CHECK ((etat = 'tenu') = (tenu_le IS NOT NULL AND auteur_personne_id IS NOT NULL)),
    CONSTRAINT ori_entretien_annule_ck CHECK ((etat = 'annule') = (motif_annulation IS NOT NULL)),
    CONSTRAINT ori_entretien_suites_ck CHECK (suites_publiees_le IS NULL OR (etat = 'tenu' AND suites IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS ori_entretien_eleve_idx ON public.ori_entretien (etablissement_id, eleve_id, annee_id);

CREATE TABLE IF NOT EXISTS public.ori_entretien_participant (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    entretien_id UUID NOT NULL,
    personne_id UUID NOT NULL,
    qualite TEXT NOT NULL CHECK (qualite IN ('eleve', 'titulaire', 'pp', 'referent', 'direction', 'autre')),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ori_entretien_participant_uq UNIQUE (etablissement_id, entretien_id, personne_id),
    CONSTRAINT ori_entretien_participant_entretien_fk FOREIGN KEY (etablissement_id, entretien_id)
        REFERENCES public.ori_entretien (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ori_entretien_participant_personne_fk FOREIGN KEY (etablissement_id, personne_id)
        REFERENCES public.ent_personne (etablissement_id, id) ON DELETE RESTRICT
);

-- Rencontre parents-élève-professeurs attendue pour chaque élève de 3e et de 2de (suivie élève par élève, R-OR9).
CREATE TABLE IF NOT EXISTS public.ori_rencontre_attendue (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    etat TEXT NOT NULL DEFAULT 'attendue' CHECK (etat IN ('attendue', 'proposee', 'faite', 'refusee', 'impossible')),
    motif TEXT CHECK (motif IS NULL OR (char_length(btrim(motif)) BETWEEN 1 AND 400 AND motif !~ '[\r\n]')),
    entretien_id UUID,
    maj_par UUID,
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ori_rencontre_attendue_uq UNIQUE (etablissement_id, annee_id, eleve_id),
    CONSTRAINT ori_rencontre_attendue_motif_ck CHECK (etat NOT IN ('refusee', 'impossible') OR motif IS NOT NULL),
    CONSTRAINT ori_rencontre_attendue_annee_fk FOREIGN KEY (annee_id, etablissement_id)
        REFERENCES public.ent_annee_scolaire (id, etablissement_id) ON DELETE RESTRICT,
    CONSTRAINT ori_rencontre_attendue_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ori_rencontre_attendue_entretien_fk FOREIGN KEY (etablissement_id, entretien_id)
        REFERENCES public.ori_entretien (etablissement_id, id) ON DELETE RESTRICT
);

-- Fait que la psychologue choisit de partager : sans contenu (R-OR21). Retrait daté, jamais de suppression.
CREATE TABLE IF NOT EXISTS public.ori_fait_psy_partage (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    le DATE NOT NULL,
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120 AND libelle !~ '[\r\n]'),
    partage_par UUID NOT NULL,
    retire_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ori_fait_psy_partage_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ori_fait_psy_partage_eleve_idx ON public.ori_fait_psy_partage (etablissement_id, eleve_id);

-- Un entretien tenu ne s'efface pas ; ses champs de compte rendu ne se réécrivent pas hors des gestes prévus (version +1).
CREATE OR REPLACE FUNCTION public.ori_entretien_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF OLD.etat <> 'demande' THEN
            RAISE EXCEPTION 'ori_entretien : un entretien fixé, tenu ou annulé ne s''efface pas' USING ERRCODE = '23514';
        END IF;
        RETURN OLD;
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id OR NEW.annee_id IS DISTINCT FROM OLD.annee_id THEN
        RAISE EXCEPTION 'ori_entretien : l''élève et l''année d''un entretien ne changent pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.etat = 'annule' THEN
        RAISE EXCEPTION 'ori_entretien : un entretien annulé ne change plus' USING ERRCODE = '23514';
    END IF;
    IF NEW.version <> OLD.version + 1 THEN
        RAISE EXCEPTION 'ori_entretien : la version monte d''un cran à chaque modification' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ori_entretien_garde ON public.ori_entretien;
CREATE TRIGGER ori_entretien_garde BEFORE UPDATE OR DELETE ON public.ori_entretien
    FOR EACH ROW EXECUTE FUNCTION public.ori_entretien_garde();

-- Un fait partagé ne s'efface pas : on le retire (`retire_le`).
CREATE OR REPLACE FUNCTION public.ori_fait_psy_partage_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ori_fait_psy_partage : un fait partagé ne s''efface pas (retirez-le)' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id OR NEW.le IS DISTINCT FROM OLD.le
       OR NEW.libelle IS DISTINCT FROM OLD.libelle OR NEW.partage_par IS DISTINCT FROM OLD.partage_par THEN
        RAISE EXCEPTION 'ori_fait_psy_partage : seul le retrait modifie un fait partagé' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ori_fait_psy_partage_garde ON public.ori_fait_psy_partage;
CREATE TRIGGER ori_fait_psy_partage_garde BEFORE UPDATE OR DELETE ON public.ori_fait_psy_partage
    FOR EACH ROW EXECUTE FUNCTION public.ori_fait_psy_partage_garde();

SELECT ent_rls_poser(ARRAY['ori_entretien', 'ori_entretien_participant', 'ori_rencontre_attendue', 'ori_fait_psy_partage']);
