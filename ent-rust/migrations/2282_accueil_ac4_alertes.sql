-- Socle 14 (accueil, sorties et sûreté), lot AC4 « mise en sûreté » — migration 2282 (plage 2280–2299).
-- Réf. : docs/socles/14_ACCUEIL_SURETE.md §3 (R-AC14 à R-AC16) ; livraison : docs/socles/14_ACCUEIL_SURETE_AC4_LIVRAISON.md.
--
-- `ent_accueil_alerte` : une alerte de mise en sûreté (incendie, intrusion, confinement, évacuation, autre), réelle ou
-- EXERCICE. Une seule alerte ouverte par établissement. Le seul changement permis est la levée (une fois, avec son
-- auteur) ; jamais supprimée (preuve pour la commission de sécurité). `ent_accueil_alerte_pointage` : pointage d'un élève
-- « en sécurité » pendant l'alerte, ajout seul. Aucune donnée de santé, aucune colonne JSON (D-036), aucun BYTEA (E5).
-- Additive et rejouable (E8). Fonctions à `search_path` fixé.

CREATE TABLE IF NOT EXISTS public.ent_accueil_alerte (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    kind TEXT NOT NULL,
    exercice BOOLEAN NOT NULL,
    declenchee_par UUID NOT NULL REFERENCES public.ent_user (id),
    declenchee_le TIMESTAMPTZ NOT NULL,
    levee_par UUID REFERENCES public.ent_user (id),
    levee_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_accueil_alerte_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_accueil_alerte_kind_chk CHECK (kind IN ('incendie', 'intrusion', 'confinement', 'evacuation', 'autre')),
    CONSTRAINT ent_accueil_alerte_levee_chk CHECK ((levee_par IS NULL) = (levee_le IS NULL)),
    CONSTRAINT ent_accueil_alerte_ordre_chk CHECK (levee_le IS NULL OR levee_le >= declenchee_le)
);
-- Une seule alerte ouverte à la fois par établissement.
CREATE UNIQUE INDEX IF NOT EXISTS ent_accueil_alerte_ouverte_uq
    ON public.ent_accueil_alerte (etablissement_id) WHERE levee_le IS NULL;
CREATE INDEX IF NOT EXISTS ent_accueil_alerte_date_idx
    ON public.ent_accueil_alerte (etablissement_id, declenchee_le DESC);

CREATE TABLE IF NOT EXISTS public.ent_accueil_alerte_pointage (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    alerte_id UUID NOT NULL,
    eleve_id UUID NOT NULL REFERENCES public.ent_eleve (id),
    statut TEXT NOT NULL,
    par UUID NOT NULL REFERENCES public.ent_user (id),
    a TIMESTAMPTZ NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_accueil_alerte_pointage_alerte_fk FOREIGN KEY (etablissement_id, alerte_id)
        REFERENCES public.ent_accueil_alerte (etablissement_id, id),
    CONSTRAINT ent_accueil_alerte_pointage_statut_chk CHECK (statut IN ('en_securite', 'manquant'))
);
CREATE INDEX IF NOT EXISTS ent_accueil_alerte_pointage_idx
    ON public.ent_accueil_alerte_pointage (etablissement_id, alerte_id, eleve_id, a DESC);

-- Alerte : seule la levée (une fois) est permise ; jamais de suppression. Pointage : ajout seul.
CREATE OR REPLACE FUNCTION public.ent_accueil_alerte_garde() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF TG_OP = 'DELETE' OR TG_OP = 'TRUNCATE' THEN
        RAISE EXCEPTION 'une alerte de mise en sûreté ne se supprime pas' USING ERRCODE = 'check_violation';
    END IF;
    IF OLD.levee_le IS NOT NULL
       OR NEW.id <> OLD.id OR NEW.etablissement_id <> OLD.etablissement_id OR NEW.kind <> OLD.kind
       OR NEW.exercice <> OLD.exercice OR NEW.declenchee_par <> OLD.declenchee_par
       OR NEW.declenchee_le <> OLD.declenchee_le OR NEW.levee_le IS NULL THEN
        RAISE EXCEPTION 'une alerte ne se modifie que pour être levée, une seule fois' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END $$;
DROP TRIGGER IF EXISTS ent_accueil_alerte_garde_ligne ON public.ent_accueil_alerte;
CREATE TRIGGER ent_accueil_alerte_garde_ligne BEFORE UPDATE OR DELETE ON public.ent_accueil_alerte
    FOR EACH ROW EXECUTE FUNCTION public.ent_accueil_alerte_garde();
DROP TRIGGER IF EXISTS ent_accueil_alerte_sans_truncate ON public.ent_accueil_alerte;
CREATE TRIGGER ent_accueil_alerte_sans_truncate BEFORE TRUNCATE ON public.ent_accueil_alerte
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_accueil_alerte_garde();

DROP TRIGGER IF EXISTS ent_accueil_alerte_pointage_ajout_seul ON public.ent_accueil_alerte_pointage;
CREATE TRIGGER ent_accueil_alerte_pointage_ajout_seul BEFORE UPDATE OR DELETE ON public.ent_accueil_alerte_pointage
    FOR EACH ROW EXECUTE FUNCTION public.ent_accueil_ajout_seul();
DROP TRIGGER IF EXISTS ent_accueil_alerte_pointage_sans_truncate ON public.ent_accueil_alerte_pointage;
CREATE TRIGGER ent_accueil_alerte_pointage_sans_truncate BEFORE TRUNCATE ON public.ent_accueil_alerte_pointage
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_accueil_ajout_seul();

SELECT public.ent_rls_poser(ARRAY['ent_accueil_alerte', 'ent_accueil_alerte_pointage']);
