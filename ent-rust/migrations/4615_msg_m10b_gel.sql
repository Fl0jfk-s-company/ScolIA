-- 4615 — Socle 16, lot M10b (`docs/socles/16_MESSAGERIE.md` §14, §15.6, MSG-224, MSG-225) : gel des fils (preuve).
-- Réserve 4612–4689 du §27.2. Additive, rejouable. Un gel vivant par fil ; l'historique reste. Codes seulement, aucun texte libre.
CREATE TABLE IF NOT EXISTS ent_msg_gel (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fil_id UUID NOT NULL,
    etat_avant TEXT NOT NULL CHECK (etat_avant IN ('ouvert', 'clos')),
    motif TEXT NOT NULL CHECK (motif IN ('harcelement', 'maltraitance', 'procedure', 'signalement', 'autre')),
    pose_par_user_id UUID NOT NULL,
    pose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    leve_par_user_id UUID,
    leve_le TIMESTAMPTZ,
    motif_levee TEXT CHECK (motif_levee IN ('procedure_close', 'decision_direction', 'erreur')),
    FOREIGN KEY (etablissement_id, fil_id) REFERENCES ent_msg_fil (etablissement_id, id),
    CONSTRAINT ent_msg_gel_levee_chk CHECK (
        (leve_le IS NULL) = (leve_par_user_id IS NULL) AND (leve_le IS NULL) = (motif_levee IS NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_msg_gel_vivant_uq ON ent_msg_gel (etablissement_id, fil_id) WHERE leve_le IS NULL;
DO $$
BEGIN
    ALTER TABLE ent_msg_gel ENABLE ROW LEVEL SECURITY;
    ALTER TABLE ent_msg_gel FORCE ROW LEVEL SECURITY;
    DROP POLICY IF EXISTS ent_rls_etablissement ON ent_msg_gel;
    CREATE POLICY ent_rls_etablissement ON ent_msg_gel FOR ALL
        USING (etablissement_id = (SELECT ent_rls_etablissement())
            OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())))
        WITH CHECK (etablissement_id = (SELECT ent_rls_etablissement())
            OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())));
END
$$;
