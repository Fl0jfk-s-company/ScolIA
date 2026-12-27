-- Socle 9, lots X7 et X17 : registre des exports produits (quoi, pour quel périmètre, par qui, quand). Ajout seul.
-- Aucune donnée exportée n'est conservée ici. Additive et rejouable.

CREATE TABLE IF NOT EXISTS ent_ech_export (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    type_export TEXT NOT NULL CHECK (type_export IN ('lsl', 'lsun', 'notanet', 'parcoursup', 'onde', 'oneroster')),
    perimetre TEXT NOT NULL CHECK (length(perimetre) <= 200),
    nb_personnes INTEGER CHECK (nb_personnes IS NULL OR nb_personnes >= 0),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS ent_ech_export_etab ON ent_ech_export (etablissement_id, cree_le DESC);

ALTER TABLE ent_ech_export ENABLE ROW LEVEL SECURITY;
ALTER TABLE ent_ech_export FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS ent_rls_etablissement ON ent_ech_export;
CREATE POLICY ent_rls_etablissement ON ent_ech_export FOR ALL
    USING (etablissement_id = (SELECT ent_rls_etablissement())
        OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())))
    WITH CHECK (etablissement_id = (SELECT ent_rls_etablissement())
        OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())));
