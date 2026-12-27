-- 7200 — Socle 19, lot AG10 : abonnement iCal de l'agenda personnel.
--
-- Même mécanisme que l'abonnement de l'emploi du temps (458) : l'adresse porte un jeton aléatoire (244 bits) dont SEULE
-- l'empreinte SHA-256 est gardée ; il est montré une seule fois, révocable, expirant ; les droits du compte sont relus à
-- chaque lecture du flux. Une ligne n'est jamais supprimée. Additive, rejouable.

CREATE TABLE IF NOT EXISTS ent_agenda_abonnement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    user_id UUID NOT NULL REFERENCES ent_user (id),
    jeton_hash CHAR(64) NOT NULL CHECK (jeton_hash ~ '^[0-9a-f]{64}$'),
    expire_le TIMESTAMPTZ NOT NULL,
    revoque_le TIMESTAMPTZ,
    dernier_acces_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_agenda_abonnement_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_agenda_abonnement_jeton_uq UNIQUE (jeton_hash)
);
CREATE INDEX IF NOT EXISTS ent_agenda_abonnement_user_idx
    ON ent_agenda_abonnement (etablissement_id, user_id) WHERE revoque_le IS NULL;

SELECT ent_rls_poser(ARRAY['ent_agenda_abonnement']);
