-- 8051 — Socle 10, lot T2 : file des régénérations de séances demandées par un changement après publication
-- (fermeture, jour férié, grille horaire, service, poste pourvu). Additive, rejouable.
CREATE TABLE IF NOT EXISTS ent_edt_regeneration (
    etablissement_id UUID PRIMARY KEY
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    demande_le TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp()
);

SELECT ent_rls_poser(ARRAY['ent_edt_regeneration']);
