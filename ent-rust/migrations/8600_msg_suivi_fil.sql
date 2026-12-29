-- Messagerie (socle 16), compléments M2, M6 et M9 (`docs/socles/16_MESSAGERIE.md` §11.2, §19.2, §19.4) : relance d'un
-- message non lu (MSG-154), passage de main avec note (MSG-320) et redirection pendant une absence (MSG-180).
-- Plage 8600–8609. Rejouable. Aucune migration existante n'est modifiée.

-- Une relance par message, jamais deux : au-delà, on joint la famille autrement.
CREATE TABLE IF NOT EXISTS ent_msg_relance (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fil_id UUID NOT NULL,
    message_id UUID NOT NULL,
    par_user_id UUID NOT NULL,
    destinataires INTEGER NOT NULL CHECK (destinataires >= 0),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_msg_relance_uq UNIQUE (etablissement_id, message_id),
    CONSTRAINT ent_msg_relance_fil_fk FOREIGN KEY (etablissement_id, fil_id)
        REFERENCES ent_msg_fil (etablissement_id, id),
    CONSTRAINT ent_msg_relance_msg_fk FOREIGN KEY (etablissement_id, message_id)
        REFERENCES ent_msg (etablissement_id, id)
);

-- « Passer la main » : la note ne se lit que du personnel participant, jamais de la famille.
CREATE TABLE IF NOT EXISTS ent_msg_passage (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fil_id UUID NOT NULL,
    de_user_id UUID NOT NULL,
    vers_personne_id UUID NOT NULL,
    note TEXT CHECK (note IS NULL OR length(note) <= 500),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_msg_passage_fil_fk FOREIGN KEY (etablissement_id, fil_id)
        REFERENCES ent_msg_fil (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_msg_passage_fil_idx ON ent_msg_passage (etablissement_id, fil_id);

-- Pendant une absence : « écrivez plutôt à… ». Jamais de motif.
CREATE TABLE IF NOT EXISTS ent_msg_redirection (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    user_id UUID NOT NULL,
    du DATE NOT NULL,
    au DATE NOT NULL,
    vers_personne_id UUID,
    vers_boite_id UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    annulee_le TIMESTAMPTZ,
    CONSTRAINT ent_msg_redirection_dates_chk CHECK (au >= du),
    CONSTRAINT ent_msg_redirection_cible_chk CHECK ((vers_personne_id IS NULL) <> (vers_boite_id IS NULL)),
    CONSTRAINT ent_msg_redirection_boite_fk FOREIGN KEY (etablissement_id, vers_boite_id)
        REFERENCES ent_msg_boite (etablissement_id, id)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_msg_redirection_active_uq
    ON ent_msg_redirection (etablissement_id, user_id) WHERE annulee_le IS NULL;

DO $$
DECLARE
    t text;
    tables text[] := ARRAY['ent_msg_relance', 'ent_msg_passage', 'ent_msg_redirection'];
BEGIN
    FOREACH t IN ARRAY tables LOOP
        EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', t);
        EXECUTE format('ALTER TABLE %I FORCE ROW LEVEL SECURITY', t);
        EXECUTE format('DROP POLICY IF EXISTS ent_rls_etablissement ON %I', t);
        EXECUTE format(
            'CREATE POLICY ent_rls_etablissement ON %I FOR ALL '
            'USING (etablissement_id = (SELECT ent_rls_etablissement()) '
            '  OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict()))) '
            'WITH CHECK (etablissement_id = (SELECT ent_rls_etablissement()) '
            '  OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())))',
            t);
    END LOOP;
END
$$;
