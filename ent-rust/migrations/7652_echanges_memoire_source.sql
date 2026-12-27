-- Socle 9, lot X2b : mémoire de la source. On ne garde que l'empreinte (HMAC) de la dernière valeur reçue, jamais la
-- valeur. Additive et rejouable.
CREATE TABLE IF NOT EXISTS ent_ech_memoire (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL REFERENCES ent_eleve (id) ON DELETE CASCADE,
    champ TEXT NOT NULL CHECK (champ IN ('nom', 'prenom', 'date_naissance', 'sexe')),
    empreinte CHAR(64) NOT NULL,
    version_normalisation SMALLINT NOT NULL,
    version_cle SMALLINT NOT NULL,
    recu_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, eleve_id, champ)
);

ALTER TABLE ent_ech_memoire ENABLE ROW LEVEL SECURITY;
ALTER TABLE ent_ech_memoire FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS ent_rls_etablissement ON ent_ech_memoire;
CREATE POLICY ent_rls_etablissement ON ent_ech_memoire FOR ALL
    USING (etablissement_id = (SELECT ent_rls_etablissement())
        OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())))
    WITH CHECK (etablissement_id = (SELECT ent_rls_etablissement())
        OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())));
