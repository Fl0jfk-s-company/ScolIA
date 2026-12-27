-- Socle 6, lot P16 (PRS-116) : procès-verbal d'installation. Additif et rejouable.
-- La date réelle de prise de fonctions reste sur l'engagement (`installe_le`, migration 352) ; cette table relie un engagement au
-- document signé (module Documents). Le dossier d'arrivée (PRS-117, PRS-118) n'a pas de table : ses pièces sont celles du socle 7.
CREATE TABLE IF NOT EXISTS ent_agent_installation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    engagement_id UUID NOT NULL,
    installe_le DATE NOT NULL,
    document_id UUID NOT NULL,
    circuit_id UUID NOT NULL,
    etabli_par_user_id UUID NOT NULL REFERENCES ent_user (id),
    etabli_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_agent_installation_document_uq UNIQUE (etablissement_id, document_id),
    CONSTRAINT ent_agent_installation_engagement_fk FOREIGN KEY (etablissement_id, engagement_id)
        REFERENCES ent_agent_engagement (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_agent_installation_engagement_idx
    ON ent_agent_installation (etablissement_id, engagement_id, etabli_le DESC);

-- Un procès-verbal établi ne se modifie ni ne se supprime : une date corrigée donne un nouveau procès-verbal. L'agent se lit par
-- l'engagement, qui le suit si deux fiches sont fusionnées.
CREATE OR REPLACE FUNCTION ent_agent_installation_garde() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    RAISE EXCEPTION 'ent_agent_installation : procès-verbal figé' USING ERRCODE = '23514';
END
$$;
DROP TRIGGER IF EXISTS ent_agent_installation_garde_trg ON ent_agent_installation;
CREATE TRIGGER ent_agent_installation_garde_trg BEFORE UPDATE OR DELETE ON ent_agent_installation
    FOR EACH ROW EXECUTE FUNCTION ent_agent_installation_garde();

SELECT ent_rls_poser(ARRAY['ent_agent_installation']);
