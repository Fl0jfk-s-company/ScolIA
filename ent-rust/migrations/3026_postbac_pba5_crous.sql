-- 3026 — Socle 51 (post-bac), lot PBA5 : étudiants boursiers, dispenses d'assiduité, demandes de justificatif contradictoires,
-- liste CROUS préparée, signée par la direction puis figée (`docs/socles/51_POST_BAC_APPRENTISSAGE.md` §11, §25 ; R-PBA19 à R-PBA21).
-- Aucun échelon de bourse n'est stocké (minimisation). Aucune colonne JSON ni tableau. Additive et rejouable.
-- Les fonctions fixent leur `search_path` (garde T1).

-- ───────────────────────── 1. Boursiers déclarés (sans échelon) ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_postbac_boursier (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    annee_id UUID NOT NULL REFERENCES public.ent_annee_scolaire (id),
    source TEXT NOT NULL CHECK (source IN ('etudiant', 'crous', 'secretariat')),
    declare_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    declare_par_user_id UUID NOT NULL,
    retire_le TIMESTAMPTZ,
    CONSTRAINT ent_postbac_boursier_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_postbac_boursier_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_postbac_boursier_actif_uq
    ON public.ent_postbac_boursier (etablissement_id, eleve_id, annee_id) WHERE retire_le IS NULL;

-- ───────────────────────── 2. Dispenses d'assiduité (R-PBA21) ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_postbac_dispense_assiduite (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    du DATE NOT NULL,
    au DATE NOT NULL,
    motif_code TEXT NOT NULL CHECK (motif_code IN ('stage_etranger', 'situation_particuliere', 'amenagement_decide', 'autre')),
    objet_id UUID,
    decide_par_user_id UUID NOT NULL,
    decide_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_postbac_dispense_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_postbac_dispense_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_postbac_dispense_dates_chk CHECK (au >= du)
);
CREATE INDEX IF NOT EXISTS ent_postbac_dispense_eleve_idx ON public.ent_postbac_dispense_assiduite (etablissement_id, eleve_id, du);

-- ───────────────────────── 3. Demandes de justificatif (procédure contradictoire) ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_postbac_justificatif_demande (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    demande_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    demande_par_user_id UUID NOT NULL,
    echeance DATE NOT NULL,
    repondu_le TIMESTAMPTZ,
    objet_id UUID,
    issue TEXT CHECK (issue IS NULL OR issue IN ('justifie', 'non_justifie', 'sans_reponse')),
    conclu_par_user_id UUID,
    conclu_le TIMESTAMPTZ,
    CONSTRAINT ent_postbac_justif_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_postbac_justif_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_postbac_justif_conclusion_chk CHECK (
        (issue IS NULL) = (conclu_le IS NULL) AND (issue IS NULL) = (conclu_par_user_id IS NULL)
        AND (issue <> 'sans_reponse' OR repondu_le IS NULL))
);
CREATE INDEX IF NOT EXISTS ent_postbac_justif_eleve_idx ON public.ent_postbac_justificatif_demande (etablissement_id, eleve_id, demande_le);

-- ───────────────────────── 4. Liste CROUS et ses lignes ─────────────────────────
CREATE TABLE IF NOT EXISTS public.ent_postbac_liste_crous (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL REFERENCES public.ent_annee_scolaire (id),
    prepare_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    prepare_par_user_id UUID NOT NULL,
    signe_le TIMESTAMPTZ,
    signe_par_user_id UUID,
    transmis_le TIMESTAMPTZ,
    transmis_par_user_id UUID,
    objet_id UUID,
    CONSTRAINT ent_postbac_liste_crous_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_postbac_liste_crous_etats_chk CHECK (
        (signe_le IS NULL) = (signe_par_user_id IS NULL)
        AND (transmis_le IS NULL) = (transmis_par_user_id IS NULL)
        AND (transmis_le IS NULL OR signe_le IS NOT NULL))
);
-- Une seule liste en préparation (non signée) par année.
CREATE UNIQUE INDEX IF NOT EXISTS ent_postbac_liste_crous_en_cours_uq
    ON public.ent_postbac_liste_crous (etablissement_id, annee_id) WHERE signe_le IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_postbac_liste_crous_ligne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    liste_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('defaut_assiduite', 'abandon', 'reorientation', 'alternance', 'absence_examen')),
    date_fait DATE NOT NULL,
    demande_id UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_postbac_ligne_liste_fk FOREIGN KEY (etablissement_id, liste_id)
        REFERENCES public.ent_postbac_liste_crous (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_postbac_ligne_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_postbac_ligne_demande_fk FOREIGN KEY (etablissement_id, demande_id)
        REFERENCES public.ent_postbac_justificatif_demande (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_postbac_ligne_demande_chk CHECK ((nature = 'defaut_assiduite') = (demande_id IS NOT NULL)),
    CONSTRAINT ent_postbac_ligne_uq UNIQUE (etablissement_id, liste_id, eleve_id, nature)
);

-- ───────────────────────── 5. Gardes : traçabilité figée (R-PBA20) ─────────────────────────
-- Une liste signée est figée : ni ligne ajoutée, modifiée ou retirée ; la signature ne se retire pas ; seule la transmission
-- (et la pièce) s'ajoute. Une conclusion de demande de justificatif ne se réécrit pas.
CREATE OR REPLACE FUNCTION public.ent_trg_postbac_liste_figee() RETURNS trigger AS $$
DECLARE v_liste UUID; v_etab UUID; v_signe TIMESTAMPTZ;
BEGIN
    IF TG_TABLE_NAME = 'ent_postbac_liste_crous' THEN
        IF TG_OP = 'DELETE' THEN
            IF OLD.signe_le IS NOT NULL THEN RAISE EXCEPTION 'liste CROUS signée : suppression interdite'; END IF;
            RETURN OLD;
        END IF;
        IF OLD.signe_le IS NOT NULL AND (
            NEW.signe_le IS DISTINCT FROM OLD.signe_le OR NEW.signe_par_user_id IS DISTINCT FROM OLD.signe_par_user_id
            OR NEW.annee_id IS DISTINCT FROM OLD.annee_id OR NEW.prepare_le IS DISTINCT FROM OLD.prepare_le
            OR (OLD.transmis_le IS NOT NULL AND (NEW.transmis_le IS DISTINCT FROM OLD.transmis_le
                OR NEW.transmis_par_user_id IS DISTINCT FROM OLD.transmis_par_user_id))) THEN
            RAISE EXCEPTION 'liste CROUS signée : figée';
        END IF;
        RETURN NEW;
    END IF;
    v_liste := CASE WHEN TG_OP = 'DELETE' THEN OLD.liste_id ELSE NEW.liste_id END;
    v_etab := CASE WHEN TG_OP = 'DELETE' THEN OLD.etablissement_id ELSE NEW.etablissement_id END;
    SELECT l.signe_le INTO v_signe FROM public.ent_postbac_liste_crous l WHERE l.etablissement_id = v_etab AND l.id = v_liste;
    IF v_signe IS NOT NULL THEN
        RAISE EXCEPTION 'liste CROUS signée : ses lignes sont figées';
    END IF;
    RETURN CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

DROP TRIGGER IF EXISTS ent_postbac_liste_figee ON public.ent_postbac_liste_crous;
CREATE TRIGGER ent_postbac_liste_figee BEFORE UPDATE OR DELETE ON public.ent_postbac_liste_crous
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_postbac_liste_figee();
DROP TRIGGER IF EXISTS ent_postbac_ligne_figee ON public.ent_postbac_liste_crous_ligne;
CREATE TRIGGER ent_postbac_ligne_figee BEFORE INSERT OR UPDATE OR DELETE ON public.ent_postbac_liste_crous_ligne
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_postbac_liste_figee();

CREATE OR REPLACE FUNCTION public.ent_trg_postbac_justificatif_conclusion() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'demande de justificatif : suppression interdite (procédure contradictoire tracée)';
    END IF;
    IF NEW.eleve_id IS DISTINCT FROM OLD.eleve_id OR NEW.demande_le IS DISTINCT FROM OLD.demande_le
       OR NEW.echeance IS DISTINCT FROM OLD.echeance OR NEW.demande_par_user_id IS DISTINCT FROM OLD.demande_par_user_id THEN
        RAISE EXCEPTION 'demande de justificatif : la demande ne se réécrit pas';
    END IF;
    IF OLD.issue IS NOT NULL AND (NEW.issue IS DISTINCT FROM OLD.issue OR NEW.repondu_le IS DISTINCT FROM OLD.repondu_le
       OR NEW.objet_id IS DISTINCT FROM OLD.objet_id) THEN
        RAISE EXCEPTION 'demande de justificatif : conclusion non modifiable';
    END IF;
    RETURN NEW;
END
$$ LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp;

DROP TRIGGER IF EXISTS ent_postbac_justificatif_conclusion ON public.ent_postbac_justificatif_demande;
CREATE TRIGGER ent_postbac_justificatif_conclusion BEFORE UPDATE OR DELETE ON public.ent_postbac_justificatif_demande
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_postbac_justificatif_conclusion();

SELECT ent_rls_poser(ARRAY['ent_postbac_boursier', 'ent_postbac_dispense_assiduite', 'ent_postbac_justificatif_demande',
    'ent_postbac_liste_crous', 'ent_postbac_liste_crous_ligne']);
