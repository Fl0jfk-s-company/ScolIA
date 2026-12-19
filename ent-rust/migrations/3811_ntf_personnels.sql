-- Socle 8, lot N12 (personnels) — migration 3811 : suivi d'un élève par un personnel (NTF-153).
-- Réf. : docs/socles/08_NOTIFICATIONS.md §19 (`ent_ntf_suivi_eleve`), §17.14 NTF-153, R-N66, S-61, Q-N43.
--
-- Additive et rejouable. Aucune donnée semi-structurée ni tableau (D-036) : les natures suivies sont des lignes de
-- `ent_ntf_suivi_nature` (aucune ligne = toutes les natures que le droit de lecture du personnel autorise). La durée
-- d'un suivi est bornée en base (3 mois, S-61) ; un renouvellement est un NOUVEAU suivi (le précédent est terminé),
-- jamais une prolongation silencieuse. L'élève et sa famille ne voient pas ce suivi (outil interne, Q-N43).
-- L'indisponibilité d'un personnel (congé, suspension, pause) n'a pas de table propre : elle est lue dans les
-- tables du socle 6 (`ent_agent`, `ent_agent_engagement_suspension`) et du socle 15 (`ent_absp_absence`).

CREATE TABLE IF NOT EXISTS ent_ntf_suivi_eleve (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    agent_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    depuis TIMESTAMPTZ NOT NULL,
    jusqua TIMESTAMPTZ NOT NULL,
    -- Fin anticipée ou remplacement par un renouvellement : le suivi est clos, jamais supprimé.
    termine_le TIMESTAMPTZ,
    renouvelle_de UUID,
    cree_par UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ntf_suivi_eleve_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ntf_suivi_eleve_duree_chk CHECK (jusqua > depuis AND jusqua - depuis <= interval '93 days'),
    CONSTRAINT ent_ntf_suivi_eleve_agent_fk FOREIGN KEY (etablissement_id, agent_id)
        REFERENCES ent_agent (etablissement_id, id),
    CONSTRAINT ent_ntf_suivi_eleve_precedent_fk FOREIGN KEY (etablissement_id, renouvelle_de)
        REFERENCES ent_ntf_suivi_eleve (etablissement_id, id)
);
-- Un seul suivi en cours par personnel et par élève.
CREATE UNIQUE INDEX IF NOT EXISTS ent_ntf_suivi_eleve_actif_uq
    ON ent_ntf_suivi_eleve (etablissement_id, agent_id, eleve_id) WHERE termine_le IS NULL;
CREATE INDEX IF NOT EXISTS ent_ntf_suivi_eleve_eleve_idx
    ON ent_ntf_suivi_eleve (etablissement_id, eleve_id) WHERE termine_le IS NULL;

CREATE TABLE IF NOT EXISTS ent_ntf_suivi_nature (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    suivi_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature ~ '^[a-z][a-z0-9_.]{1,79}$'),
    PRIMARY KEY (suivi_id, nature),
    CONSTRAINT ent_ntf_suivi_nature_suivi_fk FOREIGN KEY (etablissement_id, suivi_id)
        REFERENCES ent_ntf_suivi_eleve (etablissement_id, id) ON DELETE CASCADE
);

SELECT ent_rls_poser(ARRAY['ent_ntf_suivi_eleve', 'ent_ntf_suivi_nature']);
