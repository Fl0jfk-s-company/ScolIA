-- 7601 — Socle 33 (visio), lot VI7 : activation, demi-groupes, contacts, liste prioritaire, équipement, bilan. Additive.
-- L'activation porte son type de scénario : une fermeture peut être activée sans plan validé (CVI-54), avec la trame.
CREATE TABLE IF NOT EXISTS public.ent_continuite_activation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    plan_id UUID,
    scenario_type TEXT NOT NULL CHECK (scenario_type IN ('hybride_demi_groupes', 'hybride_niveaux', 'distance_totale', 'classe_fermee')),
    motif_code TEXT NOT NULL CHECK (motif_code IN ('intemperies', 'epidemie', 'travaux', 'securite', 'autre')),
    debut DATE NOT NULL,
    fin DATE CHECK (fin IS NULL OR fin >= debut),
    decide_par UUID NOT NULL,
    decide_le TIMESTAMPTZ NOT NULL,
    desactivee_le TIMESTAMPTZ,
    desactivee_par UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_continuite_activation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_continuite_activation_plan_fk FOREIGN KEY (etablissement_id, plan_id)
        REFERENCES public.ent_continuite_plan (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_continuite_activation_dates_idx ON public.ent_continuite_activation (etablissement_id, debut);

CREATE TABLE IF NOT EXISTS public.ent_continuite_activation_perimetre (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    activation_id UUID NOT NULL,
    type TEXT NOT NULL CHECK (type IN ('etablissement', 'niveau', 'classe')),
    cible_id UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_continuite_perimetre_cible_chk CHECK ((type = 'etablissement') = (cible_id IS NULL)),
    CONSTRAINT ent_continuite_perimetre_fk FOREIGN KEY (etablissement_id, activation_id)
        REFERENCES public.ent_continuite_activation (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_continuite_perimetre_idx ON public.ent_continuite_activation_perimetre (etablissement_id, activation_id);

CREATE TABLE IF NOT EXISTS public.ent_continuite_demi_groupe_eleve (
    etablissement_id UUID NOT NULL,
    activation_id UUID NOT NULL,
    classe_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    code TEXT NOT NULL CHECK (code IN ('A', 'B')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, activation_id, eleve_id),
    CONSTRAINT ent_continuite_demi_groupe_fk FOREIGN KEY (etablissement_id, activation_id)
        REFERENCES public.ent_continuite_activation (etablissement_id, id) ON DELETE CASCADE
);

-- Contact hebdomadaire : le fait et le moyen, jamais de contenu ni de motif.
CREATE TABLE IF NOT EXISTS public.ent_continuite_contact (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    activation_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    semaine DATE NOT NULL,
    par_personne_id UUID NOT NULL,
    moyen TEXT NOT NULL CHECK (moyen IN ('visio', 'message', 'telephone', 'visite', 'sur_place', 'autre')),
    le TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_continuite_contact_fk FOREIGN KEY (etablissement_id, activation_id)
        REFERENCES public.ent_continuite_activation (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_continuite_contact_idx ON public.ent_continuite_contact (etablissement_id, activation_id, semaine, eleve_id);

-- R-VI28 : aucune colonne de motif, de commentaire ni de santé.
CREATE TABLE IF NOT EXISTS public.ent_continuite_prioritaire (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    inscrit_par UUID NOT NULL,
    debut DATE NOT NULL,
    fin DATE CHECK (fin IS NULL OR fin >= debut),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_continuite_prioritaire_ouverte_uq
    ON public.ent_continuite_prioritaire (etablissement_id, eleve_id) WHERE fin IS NULL;

-- VIS-271 : « je n'ai pas d'équipement » (déclaratif, facultatif).
CREATE TABLE IF NOT EXISTS public.ent_continuite_sans_equipement (
    etablissement_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    declare_par UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, eleve_id)
);

CREATE TABLE IF NOT EXISTS public.ent_continuite_bilan (
    etablissement_id UUID NOT NULL,
    activation_id UUID NOT NULL,
    redige_par UUID NOT NULL,
    texte TEXT NOT NULL CHECK (char_length(texte) BETWEEN 1 AND 8000),
    nb_eleves_non_joints INTEGER NOT NULL CHECK (nb_eleves_non_joints >= 0),
    materiel_non_rendu INTEGER NOT NULL CHECK (materiel_non_rendu >= 0),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, activation_id),
    CONSTRAINT ent_continuite_bilan_fk FOREIGN KEY (etablissement_id, activation_id)
        REFERENCES public.ent_continuite_activation (etablissement_id, id) ON DELETE CASCADE
);

-- Journal des décisions de continuité : ajout seul (identifiants seulement).
CREATE TABLE IF NOT EXISTS public.ent_continuite_journal (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id UUID NOT NULL,
    plan_id UUID,
    activation_id UUID,
    acteur_personne_id UUID NOT NULL,
    action_code TEXT NOT NULL CHECK (action_code IN ('plan_valide', 'plan_publie', 'activee', 'modifiee', 'desactivee', 'bilan')),
    le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS ent_continuite_journal_idx ON public.ent_continuite_journal (etablissement_id, le DESC);

CREATE OR REPLACE FUNCTION public.ent_trg_continuite_journal_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION 'journal de la continuité : ajout seul' USING ERRCODE = 'check_violation';
END
$$;
DROP TRIGGER IF EXISTS ent_continuite_journal_ajout_seul ON public.ent_continuite_journal;
CREATE TRIGGER ent_continuite_journal_ajout_seul
    BEFORE UPDATE OR DELETE ON public.ent_continuite_journal
    FOR EACH ROW EXECUTE FUNCTION public.ent_trg_continuite_journal_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_continuite_activation', 'ent_continuite_activation_perimetre', 'ent_continuite_demi_groupe_eleve',
                           'ent_continuite_contact', 'ent_continuite_prioritaire', 'ent_continuite_sans_equipement',
                           'ent_continuite_bilan', 'ent_continuite_journal']);
