-- 7214 — Socle 19, lot AG6 : lien public d'une séance. Éteint tant que le gestionnaire ne l'active pas ;
-- empreinte du secret seule en base, révocable, expiration obligatoire. Rejouable.

CREATE TABLE IF NOT EXISTS ent_agenda_session_lien (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    session_id UUID NOT NULL,
    jeton_hash TEXT NOT NULL CHECK (length(jeton_hash) = 64),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par_user_id UUID NOT NULL,
    expire_le TIMESTAMPTZ NOT NULL,
    revoque_le TIMESTAMPTZ,
    CONSTRAINT ent_agenda_session_lien_expire_ck CHECK (expire_le > cree_le),
    CONSTRAINT ent_agenda_session_lien_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_agenda_session_lien_fk FOREIGN KEY (etablissement_id, session_id)
        REFERENCES ent_agenda_session (etablissement_id, id) ON DELETE CASCADE
);
-- Un seul lien non révoqué par séance.
CREATE UNIQUE INDEX IF NOT EXISTS ent_agenda_session_lien_actif_uq
    ON ent_agenda_session_lien (etablissement_id, session_id) WHERE revoque_le IS NULL;

SELECT ent_rls_poser(ARRAY['ent_agenda_session_lien']);
