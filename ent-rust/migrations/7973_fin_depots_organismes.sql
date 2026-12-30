-- Socle 24, lot F11 : suivi du dépôt des factures aux organismes (le dépôt lui-même reste fait hors de ScolIA).
CREATE TABLE IF NOT EXISTS ent_fin_depot_organisme (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    facture_id UUID NOT NULL,
    canal TEXT NOT NULL CHECK (canal IN ('chorus_pro', 'portail', 'courriel', 'courrier')),
    statut TEXT NOT NULL CHECK (statut IN ('depose', 'accepte', 'rejete', 'paye')),
    le DATE NOT NULL,
    reference TEXT CHECK (reference IS NULL OR length(reference) <= 80),
    note TEXT CHECK (note IS NULL OR length(note) <= 300),
    saisi_par UUID NOT NULL,
    saisi_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS ent_fin_depot_organisme_idx
    ON ent_fin_depot_organisme (etablissement_id, facture_id, saisi_le DESC);

SELECT ent_rls_poser(ARRAY['ent_fin_depot_organisme']);
