-- 7010 — Prévention des atteintes aux élèves : questionnaire annuel sur les violences sexistes et sexuelles
-- (décret 2026-954 du 14 octobre 2026, art. R470-1 à R470-4), grille annuelle harcèlement (programme pHARe) et
-- registre des faits graves transmis à l'autorité académique (art. R442-6-1, arrêté du 11 février 2026).
-- **Aucune réponse d'élève n'est enregistrée** : le questionnaire VSS se passe sur papier, le numérique y est proscrit
-- (guide ministériel 2026). L'ENT garde l'organisation, les oppositions, les enveloppes, les comptes par séance et les
-- entretiens (qui, quand, quelle suite), jamais le contenu.
-- Additive et rejouable (E8) ; à la fin de `migrate.rs` (règle 38) ; aucune colonne JSON ni tableau (D-036) ; clés
-- étrangères composites (E2) ; textes bornés ; aucun DELETE (E6) ; RLS par `ent_rls_poser`.

CREATE TABLE IF NOT EXISTS public.ent_prev_reglages (
    etablissement_id UUID PRIMARY KEY CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    opposition_en_ligne BOOLEAN NOT NULL DEFAULT true,
    conservation_vss_ans SMALLINT NOT NULL DEFAULT 5 CHECK (conservation_vss_ans BETWEEN 1 AND 5),
    conservation_harcelement_ans SMALLINT NOT NULL DEFAULT 3 CHECK (conservation_harcelement_ans BETWEEN 1 AND 3),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_par UUID
);

CREATE TABLE IF NOT EXISTS public.ent_prev_campagne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    nature TEXT NOT NULL CHECK (nature IN ('vss', 'harcelement')),
    annee SMALLINT NOT NULL CHECK (annee BETWEEN 2020 AND 2100),
    passation_debut DATE NOT NULL,
    passation_fin DATE NOT NULL,
    familles_informees_le DATE,
    close_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par UUID NOT NULL,
    CONSTRAINT ent_prev_campagne_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_prev_campagne_annee_uq UNIQUE (etablissement_id, nature, annee),
    CONSTRAINT ent_prev_campagne_dates_chk CHECK (passation_fin >= passation_debut)
);

-- Personnes désignées par le chef d'établissement : leur désignation seule leur ouvre la campagne.
CREATE TABLE IF NOT EXISTS public.ent_prev_designe (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    campagne_id UUID NOT NULL,
    user_id UUID NOT NULL REFERENCES public.ent_user (id),
    qualite TEXT NOT NULL CHECK (qualite IN ('enseignant', 'formee', 'examinateur')),
    designe_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    designe_par UUID NOT NULL,
    retire_le TIMESTAMPTZ,
    CONSTRAINT ent_prev_designe_campagne_fk FOREIGN KEY (etablissement_id, campagne_id)
        REFERENCES public.ent_prev_campagne (etablissement_id, id)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_prev_designe_actif_uq
    ON public.ent_prev_designe (etablissement_id, campagne_id, user_id, qualite) WHERE retire_le IS NULL;

CREATE TABLE IF NOT EXISTS public.ent_prev_seance (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    campagne_id UUID NOT NULL,
    classe_id UUID NOT NULL,
    prevue_le DATE NOT NULL,
    enseignant_user_id UUID,
    formee_user_id UUID,
    etat TEXT NOT NULL DEFAULT 'prevue' CHECK (etat IN ('prevue', 'faite', 'reportee', 'annulee')),
    recueillis INTEGER CHECK (recueillis BETWEEN 0 AND 100),
    nominatifs INTEGER CHECK (nominatifs BETWEEN 0 AND 100),
    preoccupants INTEGER CHECK (preoccupants BETWEEN 0 AND 100),
    -- Par séance : une classe ajoutée après l'information des autres familles reste à informer.
    familles_informees_le DATE,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par UUID NOT NULL,
    CONSTRAINT ent_prev_seance_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_prev_seance_comptes_chk CHECK (
        (etat = 'faite') = (recueillis IS NOT NULL AND nominatifs IS NOT NULL AND preoccupants IS NOT NULL)
        AND (recueillis IS NULL OR (nominatifs <= recueillis AND preoccupants <= recueillis))),
    CONSTRAINT ent_prev_seance_campagne_fk FOREIGN KEY (etablissement_id, campagne_id)
        REFERENCES public.ent_prev_campagne (etablissement_id, id),
    CONSTRAINT ent_prev_seance_classe_fk FOREIGN KEY (etablissement_id, classe_id)
        REFERENCES public.ent_classe (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_prev_seance_campagne_idx ON public.ent_prev_seance (etablissement_id, campagne_id, prevue_le);

-- Enveloppes papier scellées : où elles sont, jusqu'à quand, quand elles ont été détruites.
CREATE TABLE IF NOT EXISTS public.ent_prev_enveloppe (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    seance_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('courante', 'violence')),
    nombre INTEGER NOT NULL CHECK (nombre BETWEEN 1 AND 100),
    lieu TEXT NOT NULL CHECK (char_length(btrim(lieu)) BETWEEN 1 AND 200),
    scellee_le DATE NOT NULL,
    detruire_apres DATE NOT NULL,
    detruite_le DATE,
    detruite_par UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_prev_enveloppe_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_prev_enveloppe_destruction_chk CHECK ((detruite_le IS NULL) = (detruite_par IS NULL)),
    CONSTRAINT ent_prev_enveloppe_seance_fk FOREIGN KEY (etablissement_id, seance_id)
        REFERENCES public.ent_prev_seance (etablissement_id, id)
);

-- Opposition écrite d'un responsable légal (papier saisi par l'établissement, ou en ligne par le responsable).
CREATE TABLE IF NOT EXISTS public.ent_prev_opposition (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    campagne_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    origine TEXT NOT NULL CHECK (origine IN ('papier', 'en_ligne')),
    recue_le DATE NOT NULL,
    par_user_id UUID NOT NULL,
    retiree_le DATE,
    retiree_par UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_prev_opposition_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_prev_opposition_retrait_chk CHECK ((retiree_le IS NULL) = (retiree_par IS NULL)),
    CONSTRAINT ent_prev_opposition_campagne_fk FOREIGN KEY (etablissement_id, campagne_id)
        REFERENCES public.ent_prev_campagne (etablissement_id, id),
    CONSTRAINT ent_prev_opposition_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_prev_opposition_campagne_idx
    ON public.ent_prev_opposition (etablissement_id, campagne_id, eleve_id);
-- Deux envois du même geste ne font pas deux oppositions actives.
CREATE UNIQUE INDEX IF NOT EXISTS ent_prev_opposition_papier_uq
    ON public.ent_prev_opposition (etablissement_id, campagne_id, eleve_id) WHERE origine = 'papier' AND retiree_le IS NULL;
CREATE UNIQUE INDEX IF NOT EXISTS ent_prev_opposition_en_ligne_uq
    ON public.ent_prev_opposition (etablissement_id, campagne_id, eleve_id, par_user_id)
    WHERE origine = 'en_ligne' AND retiree_le IS NULL;

-- Entretien avec un élève : qui, quand, quelle suite. Jamais ce qu'il a dit ni répondu.
CREATE TABLE IF NOT EXISTS public.ent_prev_entretien (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    campagne_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    origine TEXT NOT NULL CHECK (origine IN ('questionnaire', 'demande_eleve')),
    ouvert_le DATE NOT NULL,
    ouvert_par UUID NOT NULL,
    fait_le DATE,
    fait_par UUID,
    suite TEXT CHECK (suite IN ('aucune', 'accompagnement', 'information_preoccupante', 'signalement_procureur')),
    parents_informes BOOLEAN,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_prev_entretien_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_prev_entretien_fait_chk CHECK ((fait_le IS NULL) = (fait_par IS NULL)
        AND (fait_le IS NULL) = (suite IS NULL) AND (fait_le IS NULL) = (parents_informes IS NULL)),
    CONSTRAINT ent_prev_entretien_campagne_fk FOREIGN KEY (etablissement_id, campagne_id)
        REFERENCES public.ent_prev_campagne (etablissement_id, id),
    CONSTRAINT ent_prev_entretien_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id)
);

-- Faits graves : ce que le chef d'établissement doit transmettre par « Faits établissement », et la trace de l'envoi.
CREATE TABLE IF NOT EXISTS public.ent_prev_fait_grave (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    categorie TEXT NOT NULL CHECK (categorie IN ('violence_physique', 'violence_sexuelle', 'harcelement',
        'mise_en_danger', 'deces_suicide', 'securite_intrusion', 'autre')),
    date_faits DATE NOT NULL,
    resume TEXT NOT NULL CHECK (char_length(btrim(resume)) BETWEEN 1 AND 1000),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par UUID NOT NULL,
    transmis_le DATE,
    reference TEXT CHECK (reference IS NULL OR char_length(btrim(reference)) BETWEEN 1 AND 100),
    transmis_par UUID,
    CONSTRAINT ent_prev_fait_grave_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_prev_fait_grave_transmis_chk CHECK ((transmis_le IS NULL) = (transmis_par IS NULL))
);

-- Journal des lectures et gestes sensibles (ajout seul).
CREATE TABLE IF NOT EXISTS public.ent_prev_journal (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    objet_type TEXT NOT NULL CHECK (char_length(objet_type) BETWEEN 1 AND 40),
    objet_id UUID NOT NULL,
    action TEXT NOT NULL CHECK (char_length(action) BETWEEN 1 AND 40),
    acteur_user_id UUID NOT NULL,
    le TIMESTAMPTZ NOT NULL DEFAULT now()
);

SELECT ent_rls_poser(ARRAY['ent_prev_reglages', 'ent_prev_campagne', 'ent_prev_designe', 'ent_prev_seance',
    'ent_prev_enveloppe', 'ent_prev_opposition', 'ent_prev_entretien', 'ent_prev_fait_grave', 'ent_prev_journal']);
