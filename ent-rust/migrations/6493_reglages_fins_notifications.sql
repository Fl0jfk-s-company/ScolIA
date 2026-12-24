-- EQ010 et EQ037 : quatre lignes de réglage par personne et heures calmes de fin de semaine. Rejouable.
ALTER TABLE ent_preference_notification ADD COLUMN IF NOT EXISTS calme_we_debut SMALLINT;
ALTER TABLE ent_preference_notification ADD COLUMN IF NOT EXISTS calme_we_fin SMALLINT;

CREATE TABLE IF NOT EXISTS ent_preference_notification_ligne (
    etablissement_id UUID NOT NULL,
    user_id          UUID NOT NULL,
    ligne            TEXT NOT NULL CHECK (ligne IN ('absences', 'travail', 'argent', 'vie')),
    canal_email      BOOLEAN NOT NULL,
    canal_sms        BOOLEAN NOT NULL,
    canal_push       BOOLEAN NOT NULL,
    resume           TEXT NOT NULL CHECK (resume IN ('immediat', 'quotidien')),
    maj_le           TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, user_id, ligne),
    CONSTRAINT ent_pref_ligne_canal_chk CHECK (canal_email OR canal_sms OR canal_push)
);

DO $$
BEGIN
    ALTER TABLE ent_preference_notification_ligne ENABLE ROW LEVEL SECURITY;
    ALTER TABLE ent_preference_notification_ligne FORCE ROW LEVEL SECURITY;
    DROP POLICY IF EXISTS ent_rls_etablissement ON ent_preference_notification_ligne;
    CREATE POLICY ent_rls_etablissement ON ent_preference_notification_ligne FOR ALL
        USING (etablissement_id = (SELECT ent_rls_etablissement())
            OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())))
        WITH CHECK (etablissement_id = (SELECT ent_rls_etablissement())
            OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())));
END
$$;
