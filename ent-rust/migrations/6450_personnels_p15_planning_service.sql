-- 6450 — Socle 6, lot P15a « planning de service » (`06_PERSONNELS.md` §8.14, §10.11, R-P10 ; PRS-133, PRS-134, PRS-135).
--
-- Postes de service des personnels non enseignants (surveillance, accueil, restauration, entretien, nuit d'internat,
-- astreinte) ; cycles de semaines A/B portés par des règles d'agent ; exceptions datées (ajout, retrait) ; échanges de
-- service entre deux agents, validés par le responsable. Aucune donnée de paie : seules des heures planifiées sont
-- comparées aux heures dues de l'engagement (R-P10). Les jours fermés et les semaines A/B sont LUS au socle 5
-- (`ent_periode_vacances`, `ent_edt_calendrier_ab`), les absences au socle 15 (`ent_absp_absence`) : rien n'est recopié.
-- Additive et rejouable ; fonction à `search_path` fixé ; RLS par `ent_rls_poser`.

CREATE TABLE IF NOT EXISTS public.ent_poste_service (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    code TEXT NOT NULL CHECK (code ~ '^[a-z0-9_]{1,40}$'),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 80),
    nature TEXT NOT NULL CHECK (nature IN (
        'surveillance', 'accueil', 'restauration', 'entretien', 'internat_nuit', 'astreinte', 'autre')),
    heure_debut TIME NOT NULL,
    heure_fin TIME NOT NULL,
    -- Jours ISO (1 = lundi … 7 = dimanche) où le poste existe.
    jours SMALLINT[] NOT NULL CHECK (cardinality(jours) BETWEEN 1 AND 7 AND jours <@ ARRAY[1, 2, 3, 4, 5, 6, 7]::SMALLINT[]),
    -- NULL = toutes les semaines ; sinon semaine A ou B du calendrier de l'établissement.
    semaine TEXT CHECK (semaine IS NULL OR semaine IN ('a', 'b')),
    effectif_min SMALLINT NOT NULL DEFAULT 1 CHECK (effectif_min BETWEEN 1 AND 50),
    -- Premier jour où le poste n'existe plus ; NULL = ouvert. Un poste n'est jamais supprimé.
    ferme_le DATE,
    cree_par UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_poste_service_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_poste_service_code_uq UNIQUE (etablissement_id, code),
    -- Un poste tient dans une journée (la nuit d'internat se pose en deux postes : soir et matin).
    CONSTRAINT ent_poste_service_heures_chk CHECK (heure_fin > heure_debut)
);

CREATE TABLE IF NOT EXISTS public.ent_planning_regle (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    agent_id UUID NOT NULL,
    poste_id UUID NOT NULL,
    -- NULL = tous les jours du poste ; sinon un sous-ensemble (jours ISO).
    jours SMALLINT[] CHECK (jours IS NULL OR (cardinality(jours) BETWEEN 1 AND 7 AND jours <@ ARRAY[1, 2, 3, 4, 5, 6, 7]::SMALLINT[])),
    du DATE NOT NULL,
    au DATE,
    annule_le TIMESTAMPTZ,
    cree_par UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_planning_regle_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_planning_regle_dates_chk CHECK (au IS NULL OR au >= du),
    CONSTRAINT ent_planning_regle_agent_fk FOREIGN KEY (etablissement_id, agent_id)
        REFERENCES public.ent_agent (etablissement_id, id),
    CONSTRAINT ent_planning_regle_poste_fk FOREIGN KEY (etablissement_id, poste_id)
        REFERENCES public.ent_poste_service (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_planning_regle_agent_idx ON public.ent_planning_regle (etablissement_id, agent_id, du);
CREATE INDEX IF NOT EXISTS ent_planning_regle_poste_idx ON public.ent_planning_regle (etablissement_id, poste_id);

CREATE TABLE IF NOT EXISTS public.ent_planning_echange (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    demandeur_agent_id UUID NOT NULL,
    receveur_agent_id UUID NOT NULL,
    -- Le service que le demandeur cède au receveur.
    poste_cede_id UUID NOT NULL,
    jour_cede DATE NOT NULL,
    -- Le service que le receveur rend en échange (facultatif : un simple transfert).
    poste_rendu_id UUID,
    jour_rendu DATE,
    etat TEXT NOT NULL DEFAULT 'demande' CHECK (etat IN ('demande', 'accepte', 'valide', 'refuse', 'annule')),
    demande_par UUID NOT NULL,
    demande_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    accepte_le TIMESTAMPTZ,
    decide_par UUID,
    decide_le TIMESTAMPTZ,
    CONSTRAINT ent_planning_echange_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_planning_echange_agents_chk CHECK (demandeur_agent_id <> receveur_agent_id),
    CONSTRAINT ent_planning_echange_rendu_chk CHECK ((poste_rendu_id IS NULL) = (jour_rendu IS NULL)),
    CONSTRAINT ent_planning_echange_demandeur_fk FOREIGN KEY (etablissement_id, demandeur_agent_id)
        REFERENCES public.ent_agent (etablissement_id, id),
    CONSTRAINT ent_planning_echange_receveur_fk FOREIGN KEY (etablissement_id, receveur_agent_id)
        REFERENCES public.ent_agent (etablissement_id, id),
    CONSTRAINT ent_planning_echange_cede_fk FOREIGN KEY (etablissement_id, poste_cede_id)
        REFERENCES public.ent_poste_service (etablissement_id, id),
    CONSTRAINT ent_planning_echange_rendu_fk FOREIGN KEY (etablissement_id, poste_rendu_id)
        REFERENCES public.ent_poste_service (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_planning_echange_etat_idx ON public.ent_planning_echange (etablissement_id, etat, jour_cede);

CREATE TABLE IF NOT EXISTS public.ent_planning_exception (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    agent_id UUID NOT NULL,
    poste_id UUID NOT NULL,
    jour DATE NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('ajout', 'retrait')),
    -- Jamais de texte libre.
    motif_code TEXT NOT NULL CHECK (motif_code IN (
        'echange', 'remplacement', 'formation', 'reunion', 'besoin_service', 'recuperation', 'autre')),
    echange_id UUID,
    valide_par UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    annule_le TIMESTAMPTZ,
    CONSTRAINT ent_planning_exception_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_planning_exception_agent_fk FOREIGN KEY (etablissement_id, agent_id)
        REFERENCES public.ent_agent (etablissement_id, id),
    CONSTRAINT ent_planning_exception_poste_fk FOREIGN KEY (etablissement_id, poste_id)
        REFERENCES public.ent_poste_service (etablissement_id, id),
    CONSTRAINT ent_planning_exception_echange_fk FOREIGN KEY (etablissement_id, echange_id)
        REFERENCES public.ent_planning_echange (etablissement_id, id)
);
-- Une seule exception de même nature par agent, poste et jour tant qu'elle n'est pas annulée.
CREATE UNIQUE INDEX IF NOT EXISTS ent_planning_exception_actif_uq
    ON public.ent_planning_exception (etablissement_id, agent_id, poste_id, jour, nature) WHERE annule_le IS NULL;
CREATE INDEX IF NOT EXISTS ent_planning_exception_jour_idx ON public.ent_planning_exception (etablissement_id, jour);

-- Gardes : le contenu d'une exception ou d'un échange ne change pas (seules les étapes s'écrivent) ; pas de suppression.
CREATE OR REPLACE FUNCTION public.ent_planning_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION '%: aucune suppression (historique conservé)', TG_TABLE_NAME USING ERRCODE = '23514';
    END IF;
    IF TG_TABLE_NAME = 'ent_poste_service' THEN
        IF TG_OP = 'UPDATE' AND (NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
               OR NEW.code IS DISTINCT FROM OLD.code OR NEW.cree_par IS DISTINCT FROM OLD.cree_par
               OR (OLD.ferme_le IS NOT NULL AND NEW.ferme_le IS DISTINCT FROM OLD.ferme_le)) THEN
            RAISE EXCEPTION 'ent_poste_service : identité et fermeture ne changent pas' USING ERRCODE = '23514';
        END IF;
    ELSIF TG_TABLE_NAME = 'ent_planning_regle' THEN
        IF TG_OP = 'UPDATE' AND (NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
               OR NEW.agent_id IS DISTINCT FROM OLD.agent_id OR NEW.poste_id IS DISTINCT FROM OLD.poste_id
               OR NEW.jours IS DISTINCT FROM OLD.jours OR NEW.du IS DISTINCT FROM OLD.du
               OR (OLD.annule_le IS NOT NULL AND NEW.annule_le IS DISTINCT FROM OLD.annule_le)) THEN
            RAISE EXCEPTION 'ent_planning_regle : seule la fin ou l''annulation change' USING ERRCODE = '23514';
        END IF;
    ELSIF TG_TABLE_NAME = 'ent_planning_exception' THEN
        IF TG_OP = 'UPDATE' AND (NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
               OR NEW.agent_id IS DISTINCT FROM OLD.agent_id OR NEW.poste_id IS DISTINCT FROM OLD.poste_id
               OR NEW.jour IS DISTINCT FROM OLD.jour OR NEW.nature IS DISTINCT FROM OLD.nature
               OR NEW.motif_code IS DISTINCT FROM OLD.motif_code OR NEW.echange_id IS DISTINCT FROM OLD.echange_id
               OR NEW.valide_par IS DISTINCT FROM OLD.valide_par
               OR (OLD.annule_le IS NOT NULL AND NEW.annule_le IS DISTINCT FROM OLD.annule_le)) THEN
            RAISE EXCEPTION 'ent_planning_exception : seule l''annulation s''écrit' USING ERRCODE = '23514';
        END IF;
    ELSIF TG_TABLE_NAME = 'ent_planning_echange' THEN
        IF TG_OP = 'INSERT' AND NEW.etat <> 'demande' THEN
            RAISE EXCEPTION 'ent_planning_echange : un échange naît demandé' USING ERRCODE = '23514';
        END IF;
        IF TG_OP = 'UPDATE' THEN
            IF NEW.id IS DISTINCT FROM OLD.id OR NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id
               OR NEW.demandeur_agent_id IS DISTINCT FROM OLD.demandeur_agent_id
               OR NEW.receveur_agent_id IS DISTINCT FROM OLD.receveur_agent_id
               OR NEW.poste_cede_id IS DISTINCT FROM OLD.poste_cede_id OR NEW.jour_cede IS DISTINCT FROM OLD.jour_cede
               OR NEW.poste_rendu_id IS DISTINCT FROM OLD.poste_rendu_id OR NEW.jour_rendu IS DISTINCT FROM OLD.jour_rendu
               OR NEW.demande_par IS DISTINCT FROM OLD.demande_par OR NEW.demande_le IS DISTINCT FROM OLD.demande_le THEN
                RAISE EXCEPTION 'ent_planning_echange : le contenu d''un échange ne change pas' USING ERRCODE = '23514';
            END IF;
            IF NOT ((OLD.etat = 'demande' AND NEW.etat IN ('accepte', 'refuse', 'annule'))
                 OR (OLD.etat = 'accepte' AND NEW.etat IN ('valide', 'refuse', 'annule'))) THEN
                RAISE EXCEPTION 'ent_planning_echange : étape impossible (% vers %)', OLD.etat, NEW.etat USING ERRCODE = '23514';
            END IF;
        END IF;
    END IF;
    RETURN NEW;
END;
$$;
DROP TRIGGER IF EXISTS ent_poste_service_garde_trg ON public.ent_poste_service;
CREATE TRIGGER ent_poste_service_garde_trg BEFORE UPDATE OR DELETE ON public.ent_poste_service
    FOR EACH ROW EXECUTE FUNCTION public.ent_planning_garde();
DROP TRIGGER IF EXISTS ent_planning_regle_garde_trg ON public.ent_planning_regle;
CREATE TRIGGER ent_planning_regle_garde_trg BEFORE UPDATE OR DELETE ON public.ent_planning_regle
    FOR EACH ROW EXECUTE FUNCTION public.ent_planning_garde();
DROP TRIGGER IF EXISTS ent_planning_exception_garde_trg ON public.ent_planning_exception;
CREATE TRIGGER ent_planning_exception_garde_trg BEFORE UPDATE OR DELETE ON public.ent_planning_exception
    FOR EACH ROW EXECUTE FUNCTION public.ent_planning_garde();
DROP TRIGGER IF EXISTS ent_planning_echange_garde_trg ON public.ent_planning_echange;
CREATE TRIGGER ent_planning_echange_garde_trg BEFORE INSERT OR UPDATE OR DELETE ON public.ent_planning_echange
    FOR EACH ROW EXECUTE FUNCTION public.ent_planning_garde();

SELECT public.ent_rls_poser(ARRAY['ent_poste_service', 'ent_planning_regle', 'ent_planning_exception', 'ent_planning_echange']);
