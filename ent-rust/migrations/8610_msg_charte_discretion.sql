-- Socle 16, lot M8 (`docs/socles/16_MESSAGERIE.md` §10, MSG-128, MSG-129) : charte de la messagerie (versions publiées
-- par la direction, acceptation tracée) et fil « discret » ouvert par un élève. Additive, rejouable.
CREATE TABLE IF NOT EXISTS ent_msg_charte (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    version INTEGER NOT NULL CHECK (version >= 1),
    texte TEXT NOT NULL CHECK (char_length(btrim(texte)) BETWEEN 1 AND 6000),
    publiee_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, version)
);
CREATE TABLE IF NOT EXISTS ent_msg_charte_acceptation (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    user_id UUID NOT NULL,
    -- 0 = texte par défaut fourni (aucune version publiée par l'établissement).
    version INTEGER NOT NULL CHECK (version >= 0),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, user_id, version)
);
ALTER TABLE ent_msg_fil ADD COLUMN IF NOT EXISTS discret BOOLEAN NOT NULL DEFAULT false;
DO $$
DECLARE t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_msg_charte', 'ent_msg_charte_acceptation'] LOOP
        EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', t);
        EXECUTE format('ALTER TABLE %I FORCE ROW LEVEL SECURITY', t);
        EXECUTE format('DROP POLICY IF EXISTS ent_rls_etablissement ON %I', t);
        EXECUTE format($p$CREATE POLICY ent_rls_etablissement ON %I FOR ALL
            USING (etablissement_id = (SELECT ent_rls_etablissement())
                OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())))
            WITH CHECK (etablissement_id = (SELECT ent_rls_etablissement())
                OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())))$p$, t);
    END LOOP;
END
$$;
