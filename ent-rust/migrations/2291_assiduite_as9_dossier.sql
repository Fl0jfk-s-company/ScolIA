-- 2291 — Socle 12, lot AS9a : dossier annuel d'assiduité (R131-6) et trace de la transmission d'un signalement.
-- Réf. : 12_ASSIDUITE.md §13.3, §13.6, §22.6, R-AS16. Additive et rejouable ; RLS posée ; aucune colonne JSON.
--
-- - `ent_asd_dossier` : un dossier par élève et par année scolaire (ouvert au premier geste), un référent désigné, clos en
--   fin d'année. Jamais supprimé.
-- - `ent_asd_dossier_evenement` : la chronologie (entretien, commission éducative, engagement, référent, suite, note). Ajout
--   seul : une erreur s'annule avec un motif (la trace reste). `visible_famille` ouvre la ligne à la famille, jamais la note
--   interne (RA-10). Les contacts, courriers et absences restent dans leurs tables (AS5) et se lisent à côté.
-- - `ent_asd_signalement_transmission` : « transmis le …, par …, outil … » (ScolIA n'appelle aucun outil académique, R-AS26).

CREATE TABLE IF NOT EXISTS public.ent_asd_dossier (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    annee_scolaire TEXT NOT NULL CHECK (annee_scolaire ~ '^[0-9]{4}-[0-9]{4}$'),
    etat TEXT NOT NULL DEFAULT 'ouvert' CHECK (etat IN ('ouvert', 'clos')),
    referent_user_id UUID,
    ouvert_par UUID NOT NULL,
    ouvert_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    clos_par UUID,
    clos_le TIMESTAMPTZ,
    CONSTRAINT ent_asd_dossier_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_asd_dossier_annee_uq UNIQUE (etablissement_id, eleve_id, annee_scolaire),
    CONSTRAINT ent_asd_dossier_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES public.ent_eleve (etablissement_id, id),
    CONSTRAINT ent_asd_dossier_clos_ck CHECK ((etat = 'clos') = (clos_le IS NOT NULL AND clos_par IS NOT NULL))
);

CREATE TABLE IF NOT EXISTS public.ent_asd_dossier_evenement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    dossier_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    type TEXT NOT NULL CHECK (type IN ('entretien', 'commission', 'engagement', 'referent', 'suite', 'note')),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 500),
    echeance DATE,
    visible_famille BOOLEAN NOT NULL DEFAULT false,
    auteur_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    annule_par UUID,
    annule_le TIMESTAMPTZ,
    annule_motif TEXT CHECK (annule_motif IS NULL OR char_length(btrim(annule_motif)) BETWEEN 1 AND 200),
    CONSTRAINT ent_asd_dossier_evenement_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_asd_dossier_evenement_dossier_fk FOREIGN KEY (etablissement_id, dossier_id)
        REFERENCES public.ent_asd_dossier (etablissement_id, id),
    -- Une note interne ne s'ouvre jamais à la famille.
    CONSTRAINT ent_asd_dossier_evenement_note_ck CHECK (type <> 'note' OR visible_famille = false),
    CONSTRAINT ent_asd_dossier_evenement_annule_ck CHECK (
        (annule_le IS NULL AND annule_par IS NULL AND annule_motif IS NULL)
        OR (annule_le IS NOT NULL AND annule_par IS NOT NULL AND annule_motif IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS ent_asd_dossier_evenement_dossier_idx
    ON public.ent_asd_dossier_evenement (etablissement_id, dossier_id, cree_le);
CREATE INDEX IF NOT EXISTS ent_asd_dossier_evenement_eleve_idx
    ON public.ent_asd_dossier_evenement (etablissement_id, eleve_id, cree_le);

-- Ni suppression, ni changement d'un événement ; seule l'annulation motivée (une fois) se pose.
CREATE OR REPLACE FUNCTION public.ent_asd_dossier_evenement_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_asd_dossier_evenement : un événement ne s''efface pas (annulez-le avec un motif)' USING ERRCODE = '23514';
    END IF;
    IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
       OR NEW.dossier_id IS DISTINCT FROM OLD.dossier_id OR NEW.eleve_id IS DISTINCT FROM OLD.eleve_id
       OR NEW.type IS DISTINCT FROM OLD.type OR NEW.libelle IS DISTINCT FROM OLD.libelle
       OR NEW.echeance IS DISTINCT FROM OLD.echeance OR NEW.visible_famille IS DISTINCT FROM OLD.visible_famille
       OR NEW.auteur_id IS DISTINCT FROM OLD.auteur_id OR NEW.cree_le IS DISTINCT FROM OLD.cree_le THEN
        RAISE EXCEPTION 'ent_asd_dossier_evenement : l''événement ne change pas' USING ERRCODE = '23514';
    END IF;
    IF OLD.annule_le IS NOT NULL THEN
        RAISE EXCEPTION 'ent_asd_dossier_evenement : un événement annulé ne change plus' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_asd_dossier_evenement_garde ON public.ent_asd_dossier_evenement;
CREATE TRIGGER ent_asd_dossier_evenement_garde BEFORE UPDATE OR DELETE ON public.ent_asd_dossier_evenement
    FOR EACH ROW EXECUTE FUNCTION public.ent_asd_dossier_evenement_garde();

CREATE TABLE IF NOT EXISTS public.ent_asd_signalement_transmission (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    signalement_id UUID NOT NULL REFERENCES public.ent_signalement_assiduite (id),
    eleve_id UUID NOT NULL,
    transmis_le DATE NOT NULL,
    outil_code TEXT NOT NULL CHECK (outil_code IN ('adesco', 'mimosa', 'courrier', 'courriel', 'autre')),
    reference TEXT CHECK (reference IS NULL OR char_length(btrim(reference)) BETWEEN 1 AND 80),
    transmis_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_asd_signalement_transmission_etab_id_uq UNIQUE (etablissement_id, id),
    -- Une transmission par signalement (une erreur de date se corrige par la direction, pas ici).
    CONSTRAINT ent_asd_signalement_transmission_uq UNIQUE (etablissement_id, signalement_id)
);

CREATE OR REPLACE FUNCTION public.ent_asd_signalement_transmission_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION 'ent_asd_signalement_transmission : la trace d''une transmission ne change ni ne s''efface' USING ERRCODE = '23514';
END;
$$;
DROP TRIGGER IF EXISTS ent_asd_signalement_transmission_garde ON public.ent_asd_signalement_transmission;
CREATE TRIGGER ent_asd_signalement_transmission_garde BEFORE UPDATE OR DELETE ON public.ent_asd_signalement_transmission
    FOR EACH ROW EXECUTE FUNCTION public.ent_asd_signalement_transmission_garde();

SELECT ent_rls_poser(ARRAY['ent_asd_dossier', 'ent_asd_dossier_evenement', 'ent_asd_signalement_transmission']);
