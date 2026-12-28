-- 7269 — Socle 27, RGP-175 : comptes inactifs. Date de prévenance, puis d'anonymisation. Table de compte (D-013) :
-- sans établissement ni RLS, comme les codes de secours. Additive et rejouable.

CREATE TABLE IF NOT EXISTS ent_compte_inactivite (
    user_id      UUID PRIMARY KEY REFERENCES ent_user (id) ON DELETE CASCADE,
    prevenu_le   TIMESTAMPTZ NOT NULL,
    anonymise_le TIMESTAMPTZ,
    CONSTRAINT ent_compte_inactivite_ordre CHECK (anonymise_le IS NULL OR anonymise_le >= prevenu_le)
);
