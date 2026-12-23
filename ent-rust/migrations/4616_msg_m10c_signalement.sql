-- 4616 — Socle 16, lot M10c (`docs/socles/16_MESSAGERIE.md` §14, MSG-220, MSG-222) : signalements.
-- Réserve 4612–4689. Additive, rejouable. Codes seulement : le contenu signalé reste dans le fil, jamais copié ici.
CREATE TABLE IF NOT EXISTS ent_msg_signalement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fil_id UUID NOT NULL,
    message_id UUID,
    signale_par_user_id UUID NOT NULL,
    motif TEXT NOT NULL CHECK (motif IN ('harcelement', 'maltraitance', 'injure', 'menace', 'autre')),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    etat TEXT NOT NULL DEFAULT 'ouvert' CHECK (etat IN ('ouvert', 'traite')),
    decision TEXT CHECK (decision IN ('classe', 'gel', 'transmis')),
    traite_par_user_id UUID,
    traite_le TIMESTAMPTZ,
    FOREIGN KEY (etablissement_id, fil_id) REFERENCES ent_msg_fil (etablissement_id, id),
    FOREIGN KEY (etablissement_id, message_id) REFERENCES ent_msg (etablissement_id, id),
    CONSTRAINT ent_msg_signalement_traite_chk CHECK (
        (etat = 'traite') = (decision IS NOT NULL) AND (etat = 'traite') = (traite_par_user_id IS NOT NULL)
        AND (etat = 'traite') = (traite_le IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS ent_msg_signalement_ouvert_idx ON ent_msg_signalement (etablissement_id, cree_le) WHERE etat = 'ouvert';
CREATE UNIQUE INDEX IF NOT EXISTS ent_msg_signalement_doublon_uq
    ON ent_msg_signalement (etablissement_id, fil_id, signale_par_user_id, coalesce(message_id, '00000000-0000-0000-0000-000000000000'::uuid))
    WHERE etat = 'ouvert';
DO $$
BEGIN
    ALTER TABLE ent_msg_signalement ENABLE ROW LEVEL SECURITY;
    ALTER TABLE ent_msg_signalement FORCE ROW LEVEL SECURITY;
    DROP POLICY IF EXISTS ent_rls_etablissement ON ent_msg_signalement;
    CREATE POLICY ent_rls_etablissement ON ent_msg_signalement FOR ALL
        USING (etablissement_id = (SELECT ent_rls_etablissement())
            OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())))
        WITH CHECK (etablissement_id = (SELECT ent_rls_etablissement())
            OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())));
END
$$;
