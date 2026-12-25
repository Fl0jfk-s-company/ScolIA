-- 4613 — Socle 16, lot M10a (`docs/socles/16_MESSAGERIE.md` §10.2, R-M23, MSG-228) : référents désignés de la vigilance.
-- Réserve 4612–4689 du §27.2. Additive, rejouable. Une désignation par personne et période ; l'historique reste (`au`).
-- Le référent est désigné par la direction ; la direction n'a **pas** d'accès à l'indicateur du seul fait de son rôle.
CREATE TABLE IF NOT EXISTS ent_msg_referent (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    user_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('vigilance')),
    designe_par_user_id UUID NOT NULL,
    du TIMESTAMPTZ NOT NULL DEFAULT now(),
    au TIMESTAMPTZ,
    retire_par_user_id UUID,
    CONSTRAINT ent_msg_referent_periode_chk CHECK (au IS NULL OR au >= du),
    CONSTRAINT ent_msg_referent_retrait_chk CHECK ((au IS NULL) = (retire_par_user_id IS NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_msg_referent_actif_uq
    ON ent_msg_referent (etablissement_id, user_id, nature) WHERE au IS NULL;
DO $$
BEGIN
    ALTER TABLE ent_msg_referent ENABLE ROW LEVEL SECURITY;
    ALTER TABLE ent_msg_referent FORCE ROW LEVEL SECURITY;
    DROP POLICY IF EXISTS ent_rls_etablissement ON ent_msg_referent;
    CREATE POLICY ent_rls_etablissement ON ent_msg_referent FOR ALL
        USING (etablissement_id = (SELECT ent_rls_etablissement())
            OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())))
        WITH CHECK (etablissement_id = (SELECT ent_rls_etablissement())
            OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())));
END
$$;
