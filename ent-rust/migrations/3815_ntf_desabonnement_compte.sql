-- Socle 8, N6 : désabonnement en un clic des personnes avec un compte. Un jeton par e-mail envoyé ; seul son condensé
-- est gardé. `ligne` vide : tout l'e-mail (résumé, ou sujet sans ligne propre).
CREATE TABLE IF NOT EXISTS ent_ntf_desabonnement_compte (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    user_id UUID NOT NULL REFERENCES ent_user (id) ON DELETE CASCADE,
    ligne TEXT CHECK (ligne IN ('absences', 'travail', 'argent', 'vie')),
    jeton_hash TEXT NOT NULL,
    expire_le TIMESTAMPTZ NOT NULL,
    CONSTRAINT ent_ntf_desabonnement_compte_jeton_uq UNIQUE (etablissement_id, jeton_hash)
);
CREATE INDEX IF NOT EXISTS ent_ntf_desabonnement_compte_user_idx
    ON ent_ntf_desabonnement_compte (etablissement_id, user_id);

SELECT ent_rls_poser(ARRAY['ent_ntf_desabonnement_compte']);
