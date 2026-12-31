-- Socle 9, lot X7 (ITP-56, ITP-57, ITP-131) : trace d'export **par personne**. Chaque export inscrit au registre dit de
-- qui il porte des données (identifiants seulement, aucune valeur). Additive et rejouable.
ALTER TABLE ent_ech_export DROP CONSTRAINT IF EXISTS ent_ech_export_type_export_check;
ALTER TABLE ent_ech_export ADD CONSTRAINT ent_ech_export_type_export_check
    CHECK (type_export IN ('lsl', 'lsun', 'notanet', 'parcoursup', 'onde', 'oneroster', 'sds', 'apple', 'reversibilite', 'dossier'));

CREATE TABLE IF NOT EXISTS ent_ech_export_personne (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    export_id UUID NOT NULL REFERENCES ent_ech_export (id) ON DELETE CASCADE,
    -- `eleve` (ent_eleve), `personne` (ent_personne), `agent` (ent_agent) ou `compte` (ent_user).
    nature TEXT NOT NULL CHECK (nature IN ('eleve', 'personne', 'agent', 'compte')),
    personne_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (export_id, nature, personne_id)
);
CREATE INDEX IF NOT EXISTS ent_ech_export_personne_qui_idx ON ent_ech_export_personne (etablissement_id, nature, personne_id);

SELECT ent_rls_poser(ARRAY['ent_ech_export_personne']);
