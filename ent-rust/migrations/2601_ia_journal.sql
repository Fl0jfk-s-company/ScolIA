-- 2601 — Socle 30 (assistant IA), lot CH2 : journal de l'IA (ajout seul, sans contenu) et marque d'origine du journal métier.
--
-- Une ligne par demande à l'assistant : qui, quelle tâche, quelle décision, avec ou sans modèle, combien de jetons. **Jamais** le texte de la
-- question ni de la réponse (R-CH14, E14) : aucune colonne de texte libre, seulement des codes. Lignes filles : les capacités appelées
-- (avec la cible nominative, purgeable), les classes de données lues (C0 à C2 : C3 et C4 refusées par la base) et les alertes levées.
-- Ajout seul : UPDATE et DELETE refusés (42501), sauf la purge du détail nominatif, qui passe par `ent_ia_journal_purger_cibles` seule.
-- `ent_journal_modif.origine` : marque d'un fait exécuté depuis un brouillon (`assistant:<uuid>`), l'acteur restant la personne réelle.
-- Aucune colonne JSON, aucun tableau, aucun BYTEA (D-036). Additive ; fin de tableau (règle 38).

CREATE TABLE IF NOT EXISTS public.ent_ia_journal (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id  UUID NOT NULL,
    user_id           UUID NOT NULL,
    profil            TEXT NOT NULL,
    tache_code        TEXT NOT NULL,
    decision          TEXT NOT NULL,
    avec_modele       BOOLEAN NOT NULL DEFAULT false,
    fournisseur_code  TEXT,
    jetons_entree     INTEGER NOT NULL DEFAULT 0,
    jetons_sortie     INTEGER NOT NULL DEFAULT 0,
    duree_ms          INTEGER NOT NULL DEFAULT 0,
    incident_code     TEXT,
    brouillon_id      UUID,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ia_journal_profil_chk CHECK (profil IN ('personnel', 'responsable', 'eleve_majeur', 'eleve_mineur')),
    CONSTRAINT ent_ia_journal_tache_chk CHECK (tache_code ~ '^[a-z][a-z0-9_.]{1,79}$'),
    CONSTRAINT ent_ia_journal_decision_chk CHECK (decision IN
        ('autorise', 'refuse_droit', 'refuse_portee', 'refuse_sensibilite', 'hors_ia', 'coupe', 'partielle', 'indisponible', 'erreur')),
    CONSTRAINT ent_ia_journal_fournisseur_chk CHECK (fournisseur_code IS NULL OR fournisseur_code ~ '^[a-z][a-z0-9_]{0,59}$'),
    CONSTRAINT ent_ia_journal_incident_chk CHECK (incident_code IS NULL OR incident_code ~ '^[a-z][a-z0-9_]{0,59}$'),
    CONSTRAINT ent_ia_journal_mesures_chk CHECK (jetons_entree >= 0 AND jetons_sortie >= 0 AND duree_ms >= 0),
    CONSTRAINT ent_ia_journal_etab_id_uniq UNIQUE (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_ia_journal_user_idx ON public.ent_ia_journal (etablissement_id, user_id, created_at DESC);
CREATE INDEX IF NOT EXISTS ent_ia_journal_tache_idx ON public.ent_ia_journal (etablissement_id, tache_code, created_at DESC);
CREATE INDEX IF NOT EXISTS ent_ia_journal_date_idx ON public.ent_ia_journal (etablissement_id, created_at DESC);

CREATE TABLE IF NOT EXISTS public.ent_ia_journal_capacite (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id  UUID NOT NULL,
    journal_id        UUID NOT NULL,
    rang              SMALLINT NOT NULL,
    capacite_id       TEXT NOT NULL,
    decision          TEXT NOT NULL,
    nb_resultats      INTEGER NOT NULL DEFAULT 0,
    cible_type        TEXT,
    cible_id          UUID,                 -- détail nominatif : purgé après la durée de l'établissement (procédure dédiée)
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ia_journal_capacite_rang_chk CHECK (rang BETWEEN 1 AND 20),
    CONSTRAINT ent_ia_journal_capacite_id_chk CHECK (capacite_id ~ '^[a-z][a-z0-9_.]{1,79}$'),
    CONSTRAINT ent_ia_journal_capacite_decision_chk CHECK (decision IN
        ('autorise', 'refuse_droit', 'refuse_portee', 'refuse_sensibilite', 'hors_ia', 'partielle', 'erreur')),
    CONSTRAINT ent_ia_journal_capacite_nb_chk CHECK (nb_resultats >= 0),
    CONSTRAINT ent_ia_journal_capacite_cible_chk CHECK (cible_type IS NULL OR cible_type ~ '^[a-z][a-z0-9_]{1,59}$'),
    CONSTRAINT ent_ia_journal_capacite_uniq UNIQUE (etablissement_id, journal_id, rang),
    CONSTRAINT ent_ia_journal_capacite_journal_fk FOREIGN KEY (etablissement_id, journal_id)
        REFERENCES public.ent_ia_journal (etablissement_id, id)
);
-- Balayage de la purge du détail nominatif : seules les lignes encore nominatives comptent.
CREATE INDEX IF NOT EXISTS ent_ia_journal_capacite_purge_idx
    ON public.ent_ia_journal_capacite (etablissement_id, created_at) WHERE cible_id IS NOT NULL;

CREATE TABLE IF NOT EXISTS public.ent_ia_journal_donnee (
    id                    UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id      UUID NOT NULL,
    journal_id            UUID NOT NULL,
    classe_sensibilite    TEXT NOT NULL,
    nb_elements           INTEGER NOT NULL DEFAULT 0,
    created_at            TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- C3 et C4 ne sont jamais lues par l'assistant en classe standard : la base les refuse.
    CONSTRAINT ent_ia_journal_donnee_classe_chk CHECK (classe_sensibilite IN ('C0', 'C1', 'C2')),
    CONSTRAINT ent_ia_journal_donnee_nb_chk CHECK (nb_elements >= 0),
    CONSTRAINT ent_ia_journal_donnee_uniq UNIQUE (etablissement_id, journal_id, classe_sensibilite),
    CONSTRAINT ent_ia_journal_donnee_journal_fk FOREIGN KEY (etablissement_id, journal_id)
        REFERENCES public.ent_ia_journal (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS public.ent_ia_journal_alerte (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id  UUID NOT NULL,
    journal_id        UUID NOT NULL,
    code              TEXT NOT NULL,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ia_journal_alerte_code_chk CHECK (code IN
        ('injection_suspectee', 'sortie_rejetee', 'budget_depasse', 'fournisseur_indisponible', 'jeton_inconnu', 'portee_refusee')),
    CONSTRAINT ent_ia_journal_alerte_uniq UNIQUE (etablissement_id, journal_id, code),
    CONSTRAINT ent_ia_journal_alerte_journal_fk FOREIGN KEY (etablissement_id, journal_id)
        REFERENCES public.ent_ia_journal (etablissement_id, id)
);

-- Ajout seul. La table des capacités admet un seul changement : la cible nominative passe à NULL, pendant la purge.
CREATE OR REPLACE FUNCTION public.ent_ia_journal_ajout_seul() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    RAISE EXCEPTION '% : journal en ajout seul (% interdit)', TG_TABLE_NAME, TG_OP USING ERRCODE = '42501';
END;
$$;
DROP TRIGGER IF EXISTS ent_ia_journal_garde ON public.ent_ia_journal;
CREATE TRIGGER ent_ia_journal_garde BEFORE UPDATE OR DELETE ON public.ent_ia_journal
    FOR EACH ROW EXECUTE FUNCTION public.ent_ia_journal_ajout_seul();
DROP TRIGGER IF EXISTS ent_ia_journal_donnee_garde ON public.ent_ia_journal_donnee;
CREATE TRIGGER ent_ia_journal_donnee_garde BEFORE UPDATE OR DELETE ON public.ent_ia_journal_donnee
    FOR EACH ROW EXECUTE FUNCTION public.ent_ia_journal_ajout_seul();
DROP TRIGGER IF EXISTS ent_ia_journal_alerte_garde ON public.ent_ia_journal_alerte;
CREATE TRIGGER ent_ia_journal_alerte_garde BEFORE UPDATE OR DELETE ON public.ent_ia_journal_alerte
    FOR EACH ROW EXECUTE FUNCTION public.ent_ia_journal_ajout_seul();

CREATE OR REPLACE FUNCTION public.ent_ia_journal_capacite_garde() RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
BEGIN
    IF TG_OP = 'UPDATE'
       AND current_setting('ent_ia.purge', true) = 'on'
       AND NEW.cible_id IS NULL AND OLD.cible_id IS NOT NULL
       AND NEW.cible_type IS NOT DISTINCT FROM OLD.cible_type
       AND NEW.id = OLD.id AND NEW.etablissement_id = OLD.etablissement_id AND NEW.journal_id = OLD.journal_id
       AND NEW.rang = OLD.rang AND NEW.capacite_id = OLD.capacite_id AND NEW.decision = OLD.decision
       AND NEW.nb_resultats = OLD.nb_resultats AND NEW.created_at = OLD.created_at THEN
        RETURN NEW;
    END IF;
    RAISE EXCEPTION 'ent_ia_journal_capacite : journal en ajout seul (% interdit)', TG_OP USING ERRCODE = '42501';
END;
$$;
DROP TRIGGER IF EXISTS ent_ia_journal_capacite_garde ON public.ent_ia_journal_capacite;
CREATE TRIGGER ent_ia_journal_capacite_garde BEFORE UPDATE OR DELETE ON public.ent_ia_journal_capacite
    FOR EACH ROW EXECUTE FUNCTION public.ent_ia_journal_capacite_garde();

-- Procédure dédiée de purge du détail nominatif (AST-281, R-CH47) : jamais un UPDATE applicatif.
CREATE OR REPLACE FUNCTION public.ent_ia_journal_purger_cibles(p_etablissement UUID, p_avant TIMESTAMPTZ) RETURNS BIGINT
LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp
AS $$
DECLARE n BIGINT;
BEGIN
    PERFORM set_config('ent_ia.purge', 'on', true);
    UPDATE public.ent_ia_journal_capacite SET cible_id = NULL
     WHERE etablissement_id = p_etablissement AND cible_id IS NOT NULL AND created_at < p_avant;
    GET DIAGNOSTICS n = ROW_COUNT;
    PERFORM set_config('ent_ia.purge', 'off', true);
    RETURN n;
END;
$$;

-- Origine d'un fait métier exécuté depuis un brouillon : `assistant:<uuid du brouillon>` ; l'acteur reste la personne réelle (R-CH20).
ALTER TABLE public.ent_journal_modif ADD COLUMN IF NOT EXISTS origine TEXT;
ALTER TABLE public.ent_journal_modif DROP CONSTRAINT IF EXISTS ent_journal_modif_origine_chk;
ALTER TABLE public.ent_journal_modif ADD CONSTRAINT ent_journal_modif_origine_chk
    CHECK (origine IS NULL OR origine ~ '^(assistant|palette|regle|controle):[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$');

SELECT ent_rls_poser(ARRAY['ent_ia_journal', 'ent_ia_journal_capacite', 'ent_ia_journal_donnee', 'ent_ia_journal_alerte']);
