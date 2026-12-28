-- Socle 14 (accueil, sorties et sûreté), lot AC5 « comptes rendus d'exercice et registre de sécurité » — migration 7831.
-- Réf. : docs/socles/14_ACCUEIL_SURETE.md ; note : docs/socles/migrations/7831.md.
--
-- `ent_accueil_compte_rendu` : un compte rendu par alerte levée, chiffres repris de l'alerte, observations ; modifiable
-- tant qu'il n'est pas validé par la direction, puis figé. `ent_accueil_compte_rendu_action` : actions d'amélioration
-- (responsable, échéance) ; après validation, seul « faite » s'ajoute, une fois. `ent_accueil_exercice_reglage` :
-- périodicité des rappels d'exercice par nature (réglage de l'établissement, 0 = pas de rappel).
-- Additive et rejouable (E8). Fonctions à `search_path` fixé.

CREATE TABLE IF NOT EXISTS public.ent_accueil_compte_rendu (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    alerte_id UUID NOT NULL,
    eleves_en_classe INTEGER NOT NULL,
    internes INTEGER NOT NULL,
    visiteurs INTEGER NOT NULL,
    en_securite INTEGER NOT NULL,
    manquants INTEGER NOT NULL,
    duree_minutes INTEGER,
    observations TEXT NOT NULL DEFAULT '',
    redige_par UUID NOT NULL REFERENCES public.ent_user (id),
    redige_le TIMESTAMPTZ NOT NULL,
    valide_par UUID REFERENCES public.ent_user (id),
    valide_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_accueil_compte_rendu_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_accueil_compte_rendu_alerte_uq UNIQUE (etablissement_id, alerte_id),
    CONSTRAINT ent_accueil_compte_rendu_alerte_fk FOREIGN KEY (etablissement_id, alerte_id)
        REFERENCES public.ent_accueil_alerte (etablissement_id, id),
    CONSTRAINT ent_accueil_compte_rendu_validation_chk CHECK ((valide_par IS NULL) = (valide_le IS NULL)),
    CONSTRAINT ent_accueil_compte_rendu_chiffres_chk CHECK (
        eleves_en_classe >= 0 AND internes >= 0 AND visiteurs >= 0 AND en_securite >= 0 AND manquants >= 0),
    CONSTRAINT ent_accueil_compte_rendu_duree_chk CHECK (duree_minutes IS NULL OR duree_minutes BETWEEN 0 AND 1440),
    CONSTRAINT ent_accueil_compte_rendu_obs_chk CHECK (char_length(observations) <= 4000)
);

CREATE TABLE IF NOT EXISTS public.ent_accueil_compte_rendu_action (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    compte_rendu_id UUID NOT NULL,
    ordre INTEGER NOT NULL,
    libelle TEXT NOT NULL,
    responsable TEXT NOT NULL,
    echeance DATE NOT NULL,
    faite_par UUID REFERENCES public.ent_user (id),
    faite_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_accueil_compte_rendu_action_cr_fk FOREIGN KEY (etablissement_id, compte_rendu_id)
        REFERENCES public.ent_accueil_compte_rendu (etablissement_id, id),
    CONSTRAINT ent_accueil_compte_rendu_action_faite_chk CHECK ((faite_par IS NULL) = (faite_le IS NULL)),
    CONSTRAINT ent_accueil_compte_rendu_action_texte_chk CHECK (
        char_length(libelle) BETWEEN 1 AND 500 AND char_length(responsable) BETWEEN 1 AND 200)
);
CREATE INDEX IF NOT EXISTS ent_accueil_compte_rendu_action_idx
    ON public.ent_accueil_compte_rendu_action (etablissement_id, compte_rendu_id, ordre);

CREATE TABLE IF NOT EXISTS public.ent_accueil_exercice_reglage (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    kind TEXT NOT NULL,
    frequence_mois INTEGER NOT NULL,
    maj_par UUID NOT NULL REFERENCES public.ent_user (id),
    maj_le TIMESTAMPTZ NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, kind),
    CONSTRAINT ent_accueil_exercice_reglage_kind_chk
        CHECK (kind IN ('incendie', 'intrusion', 'confinement', 'evacuation', 'autre')),
    CONSTRAINT ent_accueil_exercice_reglage_freq_chk CHECK (frequence_mois BETWEEN 0 AND 60)
);

-- Compte rendu : jamais supprimé ; modifiable seulement tant qu'il n'est pas validé.
CREATE OR REPLACE FUNCTION public.ent_accueil_compte_rendu_garde() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF TG_OP = 'DELETE' OR TG_OP = 'TRUNCATE' THEN
        RAISE EXCEPTION 'un compte rendu du registre de sécurité ne se supprime pas' USING ERRCODE = 'check_violation';
    END IF;
    IF OLD.valide_le IS NOT NULL
       OR NEW.id <> OLD.id OR NEW.etablissement_id <> OLD.etablissement_id OR NEW.alerte_id <> OLD.alerte_id THEN
        RAISE EXCEPTION 'un compte rendu validé ne se modifie plus' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END $$;
DROP TRIGGER IF EXISTS ent_accueil_compte_rendu_garde_ligne ON public.ent_accueil_compte_rendu;
CREATE TRIGGER ent_accueil_compte_rendu_garde_ligne BEFORE UPDATE OR DELETE ON public.ent_accueil_compte_rendu
    FOR EACH ROW EXECUTE FUNCTION public.ent_accueil_compte_rendu_garde();
DROP TRIGGER IF EXISTS ent_accueil_compte_rendu_sans_truncate ON public.ent_accueil_compte_rendu;
CREATE TRIGGER ent_accueil_compte_rendu_sans_truncate BEFORE TRUNCATE ON public.ent_accueil_compte_rendu
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_accueil_compte_rendu_garde();

-- Actions : libres tant que le compte rendu n'est pas validé ; ensuite, seule la mention « faite » (une fois).
CREATE OR REPLACE FUNCTION public.ent_accueil_compte_rendu_action_garde() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
DECLARE
    valide BOOLEAN;
BEGIN
    IF TG_OP = 'TRUNCATE' THEN
        RAISE EXCEPTION 'les actions du registre de sécurité ne se vident pas' USING ERRCODE = 'check_violation';
    END IF;
    SELECT c.valide_le IS NOT NULL INTO valide FROM public.ent_accueil_compte_rendu c
     WHERE c.etablissement_id = COALESCE(NEW.etablissement_id, OLD.etablissement_id)
       AND c.id = COALESCE(NEW.compte_rendu_id, OLD.compte_rendu_id);
    IF NOT COALESCE(valide, false) THEN
        IF TG_OP = 'DELETE' THEN
            RETURN OLD;
        END IF;
        RETURN NEW;
    END IF;
    IF TG_OP <> 'UPDATE' THEN
        RAISE EXCEPTION 'les actions d''un compte rendu validé sont figées' USING ERRCODE = 'check_violation';
    END IF;
    IF OLD.faite_le IS NOT NULL OR NEW.faite_le IS NULL
       OR NEW.id <> OLD.id OR NEW.etablissement_id <> OLD.etablissement_id
       OR NEW.compte_rendu_id <> OLD.compte_rendu_id OR NEW.ordre <> OLD.ordre
       OR NEW.libelle <> OLD.libelle OR NEW.responsable <> OLD.responsable OR NEW.echeance <> OLD.echeance THEN
        RAISE EXCEPTION 'les actions d''un compte rendu validé sont figées' USING ERRCODE = 'check_violation';
    END IF;
    RETURN NEW;
END $$;
DROP TRIGGER IF EXISTS ent_accueil_compte_rendu_action_garde_ligne ON public.ent_accueil_compte_rendu_action;
CREATE TRIGGER ent_accueil_compte_rendu_action_garde_ligne
    BEFORE INSERT OR UPDATE OR DELETE ON public.ent_accueil_compte_rendu_action
    FOR EACH ROW EXECUTE FUNCTION public.ent_accueil_compte_rendu_action_garde();
DROP TRIGGER IF EXISTS ent_accueil_compte_rendu_action_sans_truncate ON public.ent_accueil_compte_rendu_action;
CREATE TRIGGER ent_accueil_compte_rendu_action_sans_truncate BEFORE TRUNCATE ON public.ent_accueil_compte_rendu_action
    FOR EACH STATEMENT EXECUTE FUNCTION public.ent_accueil_compte_rendu_action_garde();

SELECT public.ent_rls_poser(ARRAY[
    'ent_accueil_compte_rendu', 'ent_accueil_compte_rendu_action', 'ent_accueil_exercice_reglage']);
