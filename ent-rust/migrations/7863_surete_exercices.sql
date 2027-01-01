-- Socle 14 (accueil, sorties et sûreté), lot AS11 « exercices de sûreté » — migration 7863.
-- Réf. : docs/socles/14_ACCUEIL_SURETE.md (ACS-290 à 304, R-AS14, R-AS15).
--
-- `ent_surete_exercice` : un exercice planifié (scénario, date, observateurs, préalables), relié à l'alerte « exercice »
-- qui l'a réalisé, puis familles informées et transmission à la DSDEN (traces, aucun envoi à la DSDEN).
-- `ent_surete_constat` : retour d'expérience des personnels, en ajout seul.
-- Additive et rejouable (E8). Fonctions à `search_path` fixé.

CREATE TABLE IF NOT EXISTS public.ent_surete_exercice (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    kind TEXT NOT NULL,
    scenario TEXT NOT NULL,
    prevu_le DATE NOT NULL,
    observateurs TEXT NOT NULL DEFAULT '',
    forces_prevenues BOOLEAN NOT NULL DEFAULT false,
    communaute_informee BOOLEAN NOT NULL DEFAULT false,
    eleves_besoins_prepares BOOLEAN NOT NULL DEFAULT false,
    sans_arme_factice BOOLEAN NOT NULL DEFAULT false,
    alerte_id UUID,
    familles_informees_le TIMESTAMPTZ,
    transmis_le TIMESTAMPTZ,
    transmis_a TEXT,
    annule_le TIMESTAMPTZ,
    cree_par UUID NOT NULL REFERENCES public.ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_surete_exercice_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_surete_exercice_alerte_uq UNIQUE (etablissement_id, alerte_id),
    CONSTRAINT ent_surete_exercice_alerte_fk FOREIGN KEY (etablissement_id, alerte_id)
        REFERENCES public.ent_accueil_alerte (etablissement_id, id),
    CONSTRAINT ent_surete_exercice_kind_chk CHECK (kind IN ('incendie', 'intrusion', 'confinement', 'evacuation', 'autre')),
    CONSTRAINT ent_surete_exercice_textes_chk CHECK (
        char_length(scenario) BETWEEN 1 AND 2000 AND char_length(observateurs) <= 500
        AND (transmis_a IS NULL OR char_length(transmis_a) BETWEEN 1 AND 200)),
    CONSTRAINT ent_surete_exercice_transmis_chk CHECK ((transmis_le IS NULL) = (transmis_a IS NULL)),
    CONSTRAINT ent_surete_exercice_annule_chk CHECK (annule_le IS NULL OR alerte_id IS NULL)
);
CREATE INDEX IF NOT EXISTS ent_surete_exercice_date_idx
    ON public.ent_surete_exercice (etablissement_id, prevu_le DESC);

CREATE TABLE IF NOT EXISTS public.ent_surete_constat (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    exercice_id UUID NOT NULL,
    auteur UUID NOT NULL REFERENCES public.ent_user (id),
    texte TEXT NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_surete_constat_exercice_fk FOREIGN KEY (etablissement_id, exercice_id)
        REFERENCES public.ent_surete_exercice (etablissement_id, id),
    CONSTRAINT ent_surete_constat_texte_chk CHECK (char_length(texte) BETWEEN 1 AND 1000)
);
CREATE INDEX IF NOT EXISTS ent_surete_constat_idx
    ON public.ent_surete_constat (etablissement_id, exercice_id, cree_le);

DROP TRIGGER IF EXISTS ent_surete_constat_ajout_seul ON public.ent_surete_constat;
CREATE TRIGGER ent_surete_constat_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_surete_constat
    FOR EACH ROW EXECUTE FUNCTION public.ent_accueil_ajout_seul();
DROP TRIGGER IF EXISTS ent_surete_constat_sans_truncate ON public.ent_surete_constat;
CREATE TRIGGER ent_surete_constat_sans_truncate BEFORE TRUNCATE ON public.ent_surete_constat
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_accueil_ajout_seul();

SELECT public.ent_rls_poser(ARRAY['ent_surete_exercice', 'ent_surete_constat']);
