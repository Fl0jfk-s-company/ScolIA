-- 6940 — Socle 23, lots B8b, B8c et B9 : fiches de dialogue (`23_BULLETINS.md` §9, §17.7 à §17.10).
-- Contenu : questions des campagnes (options, langues, spécialités, texte libre, conditionnées à une destination), fiches par
-- élève, dépôts de la famille (versions successives, jamais réécrits), confirmations du second responsable, informations
-- tracées (condition de l'accord tacite), avis du conseil, décisions (avenants), réponses, entretiens, appel et pièces.
-- Aucun JSON, aucun BYTEA. Additive et rejouable. Les relations sont qualifiées `public.`.

-- ───────────────────────── 1. Réglages de campagne (tous par défaut) ─────────────────────────
ALTER TABLE public.orn_campagne ADD COLUMN IF NOT EXISTS delai_tacite_jours SMALLINT NOT NULL DEFAULT 10;
ALTER TABLE public.orn_campagne ADD COLUMN IF NOT EXISTS delai_reponse_jours_ouvres SMALLINT NOT NULL DEFAULT 3;
ALTER TABLE public.orn_campagne ADD COLUMN IF NOT EXISTS procedure_appel TEXT NOT NULL DEFAULT
    'Vous pouvez faire appel de la décision dans le délai indiqué. Adressez votre demande à l''établissement, qui transmet le dossier à la commission d''appel. La décision de la commission est définitive. Vous pouvez aussi, dans les deux mois, saisir le tribunal administratif.';
ALTER TABLE public.orn_campagne DROP CONSTRAINT IF EXISTS orn_campagne_delais_chk;
ALTER TABLE public.orn_campagne ADD CONSTRAINT orn_campagne_delais_chk CHECK (
    delai_tacite_jours BETWEEN 0 AND 60 AND delai_reponse_jours_ouvres BETWEEN 1 AND 30
    AND char_length(btrim(procedure_appel)) BETWEEN 1 AND 3000);

-- ───────────────────────── 2. Questions de la fiche ─────────────────────────
CREATE TABLE IF NOT EXISTS public.orn_question (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    destination_id UUID,
    nature TEXT NOT NULL,
    libelle TEXT NOT NULL,
    min_choix SMALLINT NOT NULL DEFAULT 0,
    max_choix SMALLINT NOT NULL DEFAULT 1,
    ordre SMALLINT NOT NULL DEFAULT 0,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT orn_question_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT orn_question_campagne_fk FOREIGN KEY (etablissement_id, campagne_id)
        REFERENCES public.orn_campagne (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT orn_question_destination_fk FOREIGN KEY (etablissement_id, destination_id)
        REFERENCES public.orn_destination (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT orn_question_nature_chk CHECK (nature IN ('option', 'langue', 'specialite', 'texte')),
    CONSTRAINT orn_question_libelle_chk CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 160),
    CONSTRAINT orn_question_bornes_chk CHECK (min_choix >= 0 AND max_choix >= 1 AND min_choix <= max_choix AND max_choix <= 20)
);
CREATE TABLE IF NOT EXISTS public.orn_question_choix (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    question_id UUID NOT NULL,
    libelle TEXT NOT NULL,
    ordre SMALLINT NOT NULL DEFAULT 0,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT orn_question_choix_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT orn_question_choix_question_fk FOREIGN KEY (etablissement_id, question_id)
        REFERENCES public.orn_question (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT orn_question_choix_libelle_chk CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120)
);

-- ───────────────────────── 3. Fiches ─────────────────────────
CREATE TABLE IF NOT EXISTS public.orn_fiche (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    avis_eleve TEXT,
    avis_eleve_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT orn_fiche_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT orn_fiche_eleve_uq UNIQUE (etablissement_id, campagne_id, eleve_id),
    CONSTRAINT orn_fiche_campagne_fk FOREIGN KEY (etablissement_id, campagne_id)
        REFERENCES public.orn_campagne (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT orn_fiche_eleve_fk FOREIGN KEY (eleve_id, etablissement_id)
        REFERENCES public.ent_eleve (id, etablissement_id) ON DELETE RESTRICT,
    CONSTRAINT orn_fiche_avis_eleve_chk CHECK (avis_eleve IS NULL OR char_length(btrim(avis_eleve)) BETWEEN 1 AND 2000)
);
CREATE INDEX IF NOT EXISTS orn_fiche_eleve_idx ON public.orn_fiche (etablissement_id, eleve_id);

-- Un élève sorti de la campagne (arrivé par erreur, parti) : retrait motivé, la fiche reste lisible.
ALTER TABLE public.orn_fiche ADD COLUMN IF NOT EXISTS retiree_le TIMESTAMPTZ;
ALTER TABLE public.orn_fiche ADD COLUMN IF NOT EXISTS retiree_motif TEXT;

-- ───────────────────────── 4. Dépôts de la famille (jamais réécrits) ─────────────────────────
CREATE TABLE IF NOT EXISTS public.orn_depot (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fiche_id UUID NOT NULL,
    etape TEXT NOT NULL,
    depose_par UUID NOT NULL REFERENCES public.ent_user (id),
    signataire TEXT NOT NULL,
    papier BOOLEAN NOT NULL DEFAULT false,
    commentaire TEXT,
    empreinte TEXT NOT NULL,
    depose_le TIMESTAMPTZ NOT NULL,
    remplace_le TIMESTAMPTZ,
    -- Résolution d'un désaccord par la direction : `maintien_famille` ou `avis_conseil`.
    resolution TEXT,
    resolution_motif TEXT,
    resolu_par UUID REFERENCES public.ent_user (id),
    resolu_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT orn_depot_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT orn_depot_fiche_fk FOREIGN KEY (etablissement_id, fiche_id)
        REFERENCES public.orn_fiche (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT orn_depot_etape_chk CHECK (etape IN ('demande_provisoire', 'demande_definitive')),
    CONSTRAINT orn_depot_commentaire_chk CHECK (commentaire IS NULL OR char_length(commentaire) <= 2000),
    CONSTRAINT orn_depot_resolution_chk CHECK (resolution IS NULL OR resolution IN ('maintien_famille', 'avis_conseil'))
);
CREATE UNIQUE INDEX IF NOT EXISTS orn_depot_courant_uq ON public.orn_depot (etablissement_id, fiche_id, etape)
    WHERE remplace_le IS NULL;

CREATE TABLE IF NOT EXISTS public.orn_voeu (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    depot_id UUID NOT NULL,
    rang SMALLINT NOT NULL,
    destination_id UUID NOT NULL,
    etablissement_souhaite TEXT,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT orn_voeu_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT orn_voeu_rang_uq UNIQUE (etablissement_id, depot_id, rang),
    CONSTRAINT orn_voeu_depot_fk FOREIGN KEY (etablissement_id, depot_id)
        REFERENCES public.orn_depot (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT orn_voeu_destination_fk FOREIGN KEY (etablissement_id, destination_id)
        REFERENCES public.orn_destination (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT orn_voeu_rang_chk CHECK (rang BETWEEN 1 AND 5),
    CONSTRAINT orn_voeu_etab_souhaite_chk CHECK (etablissement_souhaite IS NULL OR char_length(etablissement_souhaite) <= 200)
);
CREATE TABLE IF NOT EXISTS public.orn_reponse_question (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    voeu_id UUID NOT NULL,
    question_id UUID NOT NULL,
    choix_id UUID,
    texte TEXT,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT orn_reponse_question_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT orn_reponse_question_voeu_fk FOREIGN KEY (etablissement_id, voeu_id)
        REFERENCES public.orn_voeu (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT orn_reponse_question_question_fk FOREIGN KEY (etablissement_id, question_id)
        REFERENCES public.orn_question (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT orn_reponse_question_choix_fk FOREIGN KEY (etablissement_id, choix_id)
        REFERENCES public.orn_question_choix (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT orn_reponse_question_forme_chk CHECK ((choix_id IS NULL) <> (texte IS NULL)),
    CONSTRAINT orn_reponse_question_texte_chk CHECK (texte IS NULL OR char_length(btrim(texte)) BETWEEN 1 AND 1000)
);

CREATE TABLE IF NOT EXISTS public.orn_confirmation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    depot_id UUID NOT NULL,
    user_id UUID NOT NULL REFERENCES public.ent_user (id),
    sens TEXT NOT NULL,
    motif TEXT,
    le TIMESTAMPTZ NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT orn_confirmation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT orn_confirmation_unique_uq UNIQUE (etablissement_id, depot_id, user_id),
    CONSTRAINT orn_confirmation_depot_fk FOREIGN KEY (etablissement_id, depot_id)
        REFERENCES public.orn_depot (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT orn_confirmation_sens_chk CHECK (sens IN ('accord', 'contradiction')),
    CONSTRAINT orn_confirmation_motif_chk CHECK (motif IS NULL OR char_length(motif) <= 1000)
);

-- Qui a été informé, et quand : sans information tracée, pas d'accord tacite.
CREATE TABLE IF NOT EXISTS public.orn_information (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    depot_id UUID NOT NULL,
    user_id UUID NOT NULL REFERENCES public.ent_user (id),
    informe_le TIMESTAMPTZ NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT orn_information_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT orn_information_unique_uq UNIQUE (etablissement_id, depot_id, user_id),
    CONSTRAINT orn_information_depot_fk FOREIGN KEY (etablissement_id, depot_id)
        REFERENCES public.orn_depot (etablissement_id, id) ON DELETE RESTRICT
);

-- ───────────────────────── 5. Avis du conseil ─────────────────────────
CREATE TABLE IF NOT EXISTS public.orn_avis (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fiche_id UUID NOT NULL,
    moment TEXT NOT NULL,
    destination_id UUID NOT NULL,
    avis TEXT NOT NULL,
    options TEXT,
    motif TEXT,
    prepare_par UUID NOT NULL REFERENCES public.ent_user (id),
    publie_par UUID REFERENCES public.ent_user (id),
    publie_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT orn_avis_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT orn_avis_unique_uq UNIQUE (etablissement_id, fiche_id, moment, destination_id),
    CONSTRAINT orn_avis_fiche_fk FOREIGN KEY (etablissement_id, fiche_id)
        REFERENCES public.orn_fiche (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT orn_avis_destination_fk FOREIGN KEY (etablissement_id, destination_id)
        REFERENCES public.orn_destination (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT orn_avis_moment_chk CHECK (moment IN ('provisoire', 'proposition')),
    CONSTRAINT orn_avis_avis_chk CHECK (avis IN ('favorable', 'reserve', 'defavorable', 'autre')),
    CONSTRAINT orn_avis_options_chk CHECK (options IS NULL OR char_length(options) <= 500),
    CONSTRAINT orn_avis_motif_chk CHECK (motif IS NULL OR char_length(motif) <= 2000),
    CONSTRAINT orn_avis_publie_chk CHECK ((publie_le IS NULL) = (publie_par IS NULL))
);

-- ───────────────────────── 6. Décisions (un avenant remplace) et réponses ─────────────────────────
CREATE TABLE IF NOT EXISTS public.orn_decision (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fiche_id UUID NOT NULL,
    destination_id UUID NOT NULL,
    conforme BOOLEAN NOT NULL,
    motivation TEXT,
    motif_avenant TEXT,
    decide_par UUID NOT NULL REFERENCES public.ent_user (id),
    decide_le TIMESTAMPTZ NOT NULL,
    limite_reponse DATE NOT NULL,
    remplacee_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT orn_decision_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT orn_decision_fiche_fk FOREIGN KEY (etablissement_id, fiche_id)
        REFERENCES public.orn_fiche (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT orn_decision_destination_fk FOREIGN KEY (etablissement_id, destination_id)
        REFERENCES public.orn_destination (etablissement_id, id) ON DELETE RESTRICT,
    -- Une décision contraire à la demande est motivée par écrit (D. 331-34).
    CONSTRAINT orn_decision_motivee_chk CHECK (conforme OR char_length(btrim(coalesce(motivation, ''))) >= 10),
    CONSTRAINT orn_decision_motivation_chk CHECK (motivation IS NULL OR char_length(motivation) <= 4000)
);
CREATE UNIQUE INDEX IF NOT EXISTS orn_decision_courante_uq ON public.orn_decision (etablissement_id, fiche_id)
    WHERE remplacee_le IS NULL;

CREATE TABLE IF NOT EXISTS public.orn_reponse_decision (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    decision_id UUID NOT NULL,
    repondu_par UUID NOT NULL REFERENCES public.ent_user (id),
    sens TEXT NOT NULL,
    motif TEXT,
    le TIMESTAMPTZ NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT orn_reponse_decision_etab_id_uq UNIQUE (etablissement_id, id),
    -- La première réponse d'un responsable fait foi.
    CONSTRAINT orn_reponse_decision_unique_uq UNIQUE (etablissement_id, decision_id),
    CONSTRAINT orn_reponse_decision_fk FOREIGN KEY (etablissement_id, decision_id)
        REFERENCES public.orn_decision (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT orn_reponse_decision_sens_chk CHECK (sens IN ('accepte', 'refuse')),
    CONSTRAINT orn_reponse_decision_motif_chk CHECK (motif IS NULL OR char_length(motif) <= 2000)
);

CREATE TABLE IF NOT EXISTS public.orn_entretien (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fiche_id UUID NOT NULL,
    tenu_le DATE NOT NULL,
    participants TEXT NOT NULL,
    compte_rendu TEXT NOT NULL,
    saisi_par UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT orn_entretien_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT orn_entretien_fiche_fk FOREIGN KEY (etablissement_id, fiche_id)
        REFERENCES public.orn_fiche (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT orn_entretien_participants_chk CHECK (char_length(btrim(participants)) BETWEEN 1 AND 300),
    CONSTRAINT orn_entretien_cr_chk CHECK (char_length(btrim(compte_rendu)) BETWEEN 1 AND 2000)
);

-- ───────────────────────── 7. Appel ─────────────────────────
CREATE TABLE IF NOT EXISTS public.orn_appel (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fiche_id UUID NOT NULL,
    decision_id UUID NOT NULL,
    etat TEXT NOT NULL DEFAULT 'ouvert',
    motif_famille TEXT NOT NULL,
    demande_par UUID NOT NULL REFERENCES public.ent_user (id),
    demande_le TIMESTAMPTZ NOT NULL,
    commission TEXT,
    commission_le DATE,
    transmis_le TIMESTAMPTZ,
    issue TEXT,
    destination_id UUID,
    observations TEXT,
    decide_le TIMESTAMPTZ,
    clos_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT orn_appel_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT orn_appel_fiche_fk FOREIGN KEY (etablissement_id, fiche_id)
        REFERENCES public.orn_fiche (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT orn_appel_decision_fk FOREIGN KEY (etablissement_id, decision_id)
        REFERENCES public.orn_decision (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT orn_appel_destination_fk FOREIGN KEY (etablissement_id, destination_id)
        REFERENCES public.orn_destination (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT orn_appel_etat_chk CHECK (etat IN ('ouvert', 'transmis', 'decide', 'retire', 'clos')),
    CONSTRAINT orn_appel_issue_chk CHECK (issue IS NULL OR issue IN ('maintien_decision', 'reformation')),
    CONSTRAINT orn_appel_reformation_chk CHECK (issue IS DISTINCT FROM 'reformation' OR destination_id IS NOT NULL),
    CONSTRAINT orn_appel_motif_chk CHECK (char_length(btrim(motif_famille)) BETWEEN 1 AND 3000)
);
CREATE UNIQUE INDEX IF NOT EXISTS orn_appel_decision_uq ON public.orn_appel (etablissement_id, decision_id)
    WHERE etat <> 'retire';

CREATE TABLE IF NOT EXISTS public.orn_appel_piece (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    appel_id UUID NOT NULL,
    libelle TEXT NOT NULL,
    recue_le DATE,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT orn_appel_piece_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT orn_appel_piece_appel_fk FOREIGN KEY (etablissement_id, appel_id)
        REFERENCES public.orn_appel (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT orn_appel_piece_libelle_chk CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 160)
);

-- Un appel clos est en lecture seule, ses pièces aussi.
CREATE OR REPLACE FUNCTION public.orn_appel_clos_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    e TEXT;
BEGIN
    IF TG_TABLE_NAME = 'orn_appel' THEN
        IF TG_OP = 'DELETE' OR OLD.etat = 'clos' THEN
            RAISE EXCEPTION 'orn_appel : appel clos ou non supprimable' USING ERRCODE = '23514';
        END IF;
        RETURN NEW;
    END IF;
    SELECT etat INTO e FROM public.orn_appel
      WHERE etablissement_id = COALESCE(NEW.etablissement_id, OLD.etablissement_id) AND id = COALESCE(NEW.appel_id, OLD.appel_id);
    IF e = 'clos' THEN
        RAISE EXCEPTION 'orn_appel_piece : appel clos' USING ERRCODE = '23514';
    END IF;
    RETURN COALESCE(NEW, OLD);
END;
$$;
DROP TRIGGER IF EXISTS orn_appel_garde ON public.orn_appel;
CREATE TRIGGER orn_appel_garde BEFORE UPDATE OR DELETE ON public.orn_appel
    FOR EACH ROW EXECUTE FUNCTION public.orn_appel_clos_garde();
DROP TRIGGER IF EXISTS orn_appel_piece_garde ON public.orn_appel_piece;
CREATE TRIGGER orn_appel_piece_garde BEFORE INSERT OR UPDATE OR DELETE ON public.orn_appel_piece
    FOR EACH ROW EXECUTE FUNCTION public.orn_appel_clos_garde();

-- La structure des questions suit celle de la campagne : en brouillon seulement.
CREATE OR REPLACE FUNCTION public.orn_question_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE
    e TEXT;
BEGIN
    SELECT etat INTO e FROM public.orn_campagne
      WHERE etablissement_id = COALESCE(NEW.etablissement_id, OLD.etablissement_id) AND id = COALESCE(NEW.campagne_id, OLD.campagne_id);
    IF e IS NOT NULL AND e <> 'brouillon' THEN
        RAISE EXCEPTION 'orn_question : les questions ne changent qu''en brouillon' USING ERRCODE = '23514';
    END IF;
    RETURN COALESCE(NEW, OLD);
END;
$$;
DROP TRIGGER IF EXISTS orn_question_garde ON public.orn_question;
CREATE TRIGGER orn_question_garde BEFORE INSERT OR UPDATE OR DELETE ON public.orn_question
    FOR EACH ROW EXECUTE FUNCTION public.orn_question_garde();

-- Les vœux déposés ne se réécrivent pas.
DROP TRIGGER IF EXISTS orn_voeu_ajout_seul ON public.orn_voeu;
CREATE TRIGGER orn_voeu_ajout_seul BEFORE UPDATE OR DELETE ON public.orn_voeu
    FOR EACH ROW EXECUTE FUNCTION public.orn_ajout_seul();
DROP TRIGGER IF EXISTS orn_reponse_question_ajout_seul ON public.orn_reponse_question;
CREATE TRIGGER orn_reponse_question_ajout_seul BEFORE UPDATE OR DELETE ON public.orn_reponse_question
    FOR EACH ROW EXECUTE FUNCTION public.orn_ajout_seul();

SELECT ent_rls_poser(ARRAY['orn_question', 'orn_question_choix', 'orn_fiche', 'orn_depot', 'orn_voeu', 'orn_reponse_question',
    'orn_confirmation', 'orn_information', 'orn_avis', 'orn_decision', 'orn_reponse_decision', 'orn_entretien', 'orn_appel',
    'orn_appel_piece']);
