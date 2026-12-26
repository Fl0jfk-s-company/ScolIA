-- Socle 1, lots A8 et A9 : codes de secours, appareils connus, confirmation d'une action par passkey, délai de
-- réinitialisation des passkeys par la direction. Additif.
-- Tables de compte (D-013 : une personne, plusieurs établissements) : sans établissement ni RLS, comme les passkeys.

CREATE TABLE IF NOT EXISTS ent_code_secours (
    id          UUID PRIMARY KEY,
    user_id     UUID NOT NULL REFERENCES ent_user (id) ON DELETE CASCADE,
    code_hash   TEXT NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    utilise_le  TIMESTAMPTZ,
    UNIQUE (user_id, code_hash)
);

-- Un appareil est décrit par sa famille (« Firefox sur Windows »), jamais par une empreinte technique.
CREATE TABLE IF NOT EXISTS ent_appareil_connu (
    user_id     UUID NOT NULL REFERENCES ent_user (id) ON DELETE CASCADE,
    famille     TEXT NOT NULL CHECK (length(famille) BETWEEN 1 AND 80),
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    vu_le       TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, famille)
);

-- Les appareils des sessions déjà connues ne déclencheront pas d'alerte : ils sont repris à la première connexion de
-- chaque compte (aucun appareil connu = rien à comparer, donc pas d'alerte).

ALTER TABLE ent_passkey_challenge DROP CONSTRAINT IF EXISTS ent_passkey_challenge_kind_check;
ALTER TABLE ent_passkey_challenge ADD CONSTRAINT ent_passkey_challenge_kind_check
    CHECK (kind IN ('register', 'authenticate', 'confirmer', 'preuve'));

ALTER TABLE ent_politique_securite
    ADD COLUMN IF NOT EXISTS passkey_reset_delai_heures INTEGER NOT NULL DEFAULT 0
        CHECK (passkey_reset_delai_heures IN (0, 4, 24));
