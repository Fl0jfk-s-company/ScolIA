-- 4614 — Socle 16, lot M11a (`docs/socles/16_MESSAGERIE.md` §15, R-M38/R-M40) : lots d'élimination soumis au visa.
-- Réserve 4612–4689 du §27.2. Additive, rejouable. Un lot fige la liste des fils proposés ; il ne détruit rien par lui-même.
CREATE TABLE IF NOT EXISTS ent_msg_purge_lot (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    etat TEXT NOT NULL DEFAULT 'propose' CHECK (etat IN ('propose', 'vise', 'annule')),
    visa_reference TEXT CHECK (visa_reference IS NULL OR length(btrim(visa_reference)) BETWEEN 3 AND 200),
    vise_par_user_id UUID,
    vise_le TIMESTAMPTZ,
    CONSTRAINT ent_msg_purge_lot_visa_chk CHECK (
        (etat = 'vise') = (visa_reference IS NOT NULL AND vise_par_user_id IS NOT NULL AND vise_le IS NOT NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_msg_purge_lot_etab_id_uq ON ent_msg_purge_lot (etablissement_id, id);
CREATE TABLE IF NOT EXISTS ent_msg_purge_lot_fil (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lot_id UUID NOT NULL,
    fil_id UUID NOT NULL,
    nature TEXT NOT NULL,
    clos_le TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (lot_id, fil_id),
    FOREIGN KEY (etablissement_id, lot_id) REFERENCES ent_msg_purge_lot (etablissement_id, id)
);
-- Un fil n'est dans qu'un seul lot vivant à la fois (vérifié par le code ; l'index sert la recherche).
CREATE INDEX IF NOT EXISTS ent_msg_purge_lot_fil_fil_idx ON ent_msg_purge_lot_fil (etablissement_id, fil_id);
DO $$
DECLARE t TEXT;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_msg_purge_lot', 'ent_msg_purge_lot_fil'] LOOP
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
