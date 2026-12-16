-- Socle 18, lot FO8 — migration 2371 : campagne de renouvellement de rentrée
-- (`docs/socles/18_FORMULAIRES.md` §10, FRM-209, FRM-268, CK-40, CK-76).
--
-- Une campagne par établissement et par année scolaire : le secrétariat l'ouvre en août (« reprendre mes choix de l'an
-- dernier » est proposé à la famille avec le texte de l'année affiché) et la clôt quand elle est terminée. La campagne
-- ne décide rien : les accords restent des décisions de la famille (ent_acc_decision, ajout seul). Elle sert au message
-- d'accueil de la famille et au suivi (combien restent à renouveler). Additif, rejouable, sans JSON, sans date UTC.

CREATE TABLE IF NOT EXISTS ent_acc_campagne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    -- Année de début de l'année scolaire visée (2027 pour 2027-2028).
    annee_scolaire SMALLINT NOT NULL CHECK (annee_scolaire BETWEEN 2000 AND 2200),
    message TEXT CHECK (message IS NULL OR char_length(btrim(message)) BETWEEN 1 AND 500),
    ouverte_par_user_id UUID NOT NULL,
    ouverte_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cloturee_le TIMESTAMPTZ,
    cloturee_par_user_id UUID,
    CONSTRAINT ent_acc_campagne_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_acc_campagne_annee_uq UNIQUE (etablissement_id, annee_scolaire),
    CONSTRAINT ent_acc_campagne_cloture_chk CHECK ((cloturee_le IS NULL) = (cloturee_par_user_id IS NULL))
);

-- Une campagne ne se modifie pas et ne se supprime pas : elle se clôt une fois.
CREATE OR REPLACE FUNCTION ent_acc_campagne_garde() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF current_setting('ent.purge_etablissement', true) = 'on' THEN
        RETURN CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END;
    END IF;
    IF TG_OP = 'UPDATE' AND OLD.cloturee_le IS NULL AND NEW.cloturee_le IS NOT NULL
       AND NEW.id = OLD.id AND NEW.etablissement_id = OLD.etablissement_id AND NEW.annee_scolaire = OLD.annee_scolaire
       AND NEW.message IS NOT DISTINCT FROM OLD.message AND NEW.ouverte_par_user_id = OLD.ouverte_par_user_id
       AND NEW.ouverte_le = OLD.ouverte_le THEN
        RETURN NEW;
    END IF;
    RAISE EXCEPTION 'ent_acc_campagne : une campagne se clôt une fois, elle ne se modifie ni ne se supprime'
        USING ERRCODE = '42501';
END $$;
DROP TRIGGER IF EXISTS ent_acc_campagne_garde ON ent_acc_campagne;
CREATE TRIGGER ent_acc_campagne_garde BEFORE UPDATE OR DELETE ON ent_acc_campagne
    FOR EACH ROW EXECUTE FUNCTION ent_acc_campagne_garde();

SELECT ent_rls_poser(ARRAY['ent_acc_campagne']);
