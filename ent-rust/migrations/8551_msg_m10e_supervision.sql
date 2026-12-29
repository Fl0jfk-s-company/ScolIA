-- 8551 — Socle 16, lot M10e (`docs/socles/16_MESSAGERIE.md` §10.2, §14, MSG-227, MSG-231, MSG-232, R-M24, R-M46, R-M53) :
-- supervision motivée, export pour plainte, journal. Additive, rejouable.

-- R-M53 : sans attestation que la charte en vigueur contient la clause de supervision, aucune supervision n'est possible.
CREATE TABLE IF NOT EXISTS ent_msg_charte_supervision (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    reference TEXT NOT NULL CHECK (char_length(btrim(reference)) BETWEEN 3 AND 200),
    attestee_par_user_id UUID NOT NULL,
    attestee_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    retiree_par_user_id UUID,
    retiree_le TIMESTAMPTZ,
    CONSTRAINT ent_msg_charte_supervision_retrait_chk CHECK ((retiree_le IS NULL) = (retiree_par_user_id IS NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_msg_charte_supervision_vivante_uq
    ON ent_msg_charte_supervision (etablissement_id) WHERE retiree_le IS NULL;

-- Référents désignés de la supervision (en plus de la direction).
ALTER TABLE ent_msg_referent DROP CONSTRAINT IF EXISTS ent_msg_referent_nature_check;
ALTER TABLE ent_msg_referent ADD CONSTRAINT ent_msg_referent_nature_check CHECK (nature IN ('vigilance', 'supervision'));

-- R-M46 : un fil interne que ses participants marquent « personnel ».
ALTER TABLE ent_msg_fil ADD COLUMN IF NOT EXISTS personnel_marque_par UUID;
ALTER TABLE ent_msg_fil ADD COLUMN IF NOT EXISTS personnel_marque_le TIMESTAMPTZ;

-- Journal des accès sensibles : ajout seul. `supervision_ouverte` ouvre un droit de lecture de 24 heures.
CREATE TABLE IF NOT EXISTS ent_msg_journal_sensible (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    fil_id UUID NOT NULL,
    acteur_user_id UUID NOT NULL,
    nature TEXT NOT NULL CHECK (nature IN ('supervision_ouverte', 'supervision_lue', 'export_plainte')),
    motif TEXT CHECK (motif IS NULL OR char_length(btrim(motif)) BETWEEN 10 AND 1000),
    reference TEXT CHECK (reference IS NULL OR char_length(btrim(reference)) BETWEEN 3 AND 200),
    ouverture_id UUID,
    expire_le TIMESTAMPTZ,
    empreinte TEXT,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT clock_timestamp(),
    FOREIGN KEY (etablissement_id, fil_id) REFERENCES ent_msg_fil (etablissement_id, id),
    CONSTRAINT ent_msg_journal_sensible_champs_chk CHECK (
        (nature = 'supervision_ouverte') = (expire_le IS NOT NULL)
        AND (nature = 'supervision_lue') = (ouverture_id IS NOT NULL)
        AND (nature = 'export_plainte') = (empreinte IS NOT NULL)
        AND (nature = 'supervision_lue' OR motif IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS ent_msg_journal_sensible_idx ON ent_msg_journal_sensible (etablissement_id, cree_le DESC);
DROP TRIGGER IF EXISTS ent_msg_journal_sensible_ajout_seul ON ent_msg_journal_sensible;
CREATE TRIGGER ent_msg_journal_sensible_ajout_seul BEFORE UPDATE OR DELETE ON ent_msg_journal_sensible
    FOR EACH ROW EXECUTE FUNCTION ent_msg_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_msg_charte_supervision', 'ent_msg_journal_sensible']);
