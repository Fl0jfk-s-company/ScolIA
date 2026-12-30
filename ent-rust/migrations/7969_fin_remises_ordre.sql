-- Socle 24, lot F6 : remises d'ordre refusées (jamais reproposées), et seuil sous lequel les petites consommations
-- attendent la pièce suivante (0 : aucun seuil). Additive et rejouable.

CREATE TABLE IF NOT EXISTS ent_fin_remise_refusee (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    du DATE NOT NULL,
    au DATE NOT NULL CHECK (au >= du),
    motif TEXT NOT NULL CHECK (length(btrim(motif)) BETWEEN 3 AND 300),
    refusee_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    refusee_par UUID NOT NULL
);
CREATE INDEX IF NOT EXISTS ent_fin_remise_refusee_idx
    ON ent_fin_remise_refusee (etablissement_id, eleve_id, du);

CREATE TABLE IF NOT EXISTS ent_fin_seuil_emission (
    etablissement_id UUID PRIMARY KEY
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    seuil_centimes BIGINT NOT NULL DEFAULT 0 CHECK (seuil_centimes BETWEEN 0 AND 100000),
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    maj_par UUID NOT NULL
);

SELECT ent_rls_poser(ARRAY[
    'ent_fin_remise_refusee',
    'ent_fin_seuil_emission'
]);
