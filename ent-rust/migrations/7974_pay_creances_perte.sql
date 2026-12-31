-- Socle 25, lot P6 (PAY-199) : créance passée en perte par la direction. La dette n'est pas éteinte : elle n'est plus
-- relancée ni prélevée. Additive et rejouable.
CREATE TABLE IF NOT EXISTS ent_pay_creance_perte (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    facture_id UUID NOT NULL,
    montant_centimes BIGINT NOT NULL CHECK (montant_centimes > 0),
    motif TEXT NOT NULL CHECK (length(btrim(motif)) BETWEEN 3 AND 300),
    decide_par UUID NOT NULL,
    decide_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_pay_creance_perte_uq UNIQUE (etablissement_id, facture_id)
);

SELECT ent_rls_poser(ARRAY['ent_pay_creance_perte']);
