-- Socle 9, lot X8 (ITP-77, ITP-81, ITP-135) : suspendre un rattachement à un compte externe, et journal des connexions
-- refusées. Aucune donnée reçue du fournisseur n'est gardée dans le journal. Additive et rejouable.
ALTER TABLE ent_oidc_identity ADD COLUMN IF NOT EXISTS suspendu_le TIMESTAMPTZ;
ALTER TABLE ent_oidc_identity ADD COLUMN IF NOT EXISTS suspendu_par UUID;
ALTER TABLE ent_oidc_identity ADD COLUMN IF NOT EXISTS suspendu_motif TEXT;

CREATE TABLE IF NOT EXISTS ent_sso_refus (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fournisseur TEXT NOT NULL CHECK (length(fournisseur) <= 80),
    motif TEXT NOT NULL CHECK (motif IN ('inconnu', 'suspendu', 'non_permis', 'reponse_invalide')),
    -- Compte local, seulement quand le rattachement est connu.
    user_id UUID,
    le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS ent_sso_refus_etab_idx ON ent_sso_refus (etablissement_id, le DESC);

SELECT ent_rls_poser(ARRAY['ent_sso_refus']);
