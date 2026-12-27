-- Socle 9, lot X8 : connexion avec un compte externe, éteinte par défaut et ouverte par établissement. Un parcours de
-- liaison porte le compte connecté qui l'a lancé. Additive et rejouable.
CREATE TABLE IF NOT EXISTS ent_sso_reglage (
    etablissement_id UUID PRIMARY KEY
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    actif BOOLEAN NOT NULL DEFAULT false,
    passkey_personnel BOOLEAN NOT NULL DEFAULT true,
    modifie_par UUID,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
ALTER TABLE ent_sso_reglage ENABLE ROW LEVEL SECURITY;
ALTER TABLE ent_sso_reglage FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS ent_rls_etablissement ON ent_sso_reglage;
CREATE POLICY ent_rls_etablissement ON ent_sso_reglage FOR ALL
    USING (etablissement_id = (SELECT ent_rls_etablissement())
        OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())))
    WITH CHECK (etablissement_id = (SELECT ent_rls_etablissement())
        OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())));

ALTER TABLE ent_oidc_state ADD COLUMN IF NOT EXISTS lier_user_id UUID;

-- Un établissement dont des personnes se connectent déjà par leur fournisseur garde ce service, tel qu'il marchait ; la
-- direction peut l'éteindre ou exiger une passkey du personnel. Sans effet ensuite : lier un compte suppose un réglage.
INSERT INTO ent_sso_reglage (etablissement_id, actif, passkey_personnel)
SELECT DISTINCT p.etablissement_id, true, false
  FROM ent_oidc_provider p JOIN ent_oidc_identity i ON i.provider_id = p.id
 WHERE p.actif
ON CONFLICT (etablissement_id) DO NOTHING;
