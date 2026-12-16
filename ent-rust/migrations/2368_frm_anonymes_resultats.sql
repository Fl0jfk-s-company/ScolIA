-- Socle 18, lots FO4 (sondages anonymes) et FO6 (résultats et exports) — migration 2368
-- (`docs/socles/18_FORMULAIRES.md` §12, §15, §21.5, §21.7, §27 ; règles R-FC29, S18-07 ; actions FRM-190 à FRM-198, FRM-225 à FRM-232).
--
-- Additif, rejouable, sans JSON (D-036) et sans date UTC.
--
-- * Un formulaire peut être « anonyme ». Sa participation (`ent_frm_participation`) et ses réponses
--   (`ent_frm_soumission_anonyme`, `ent_frm_valeur_anonyme`) sont dans des tables **sans clé commune** : aucune colonne
--   n'identifie le répondant dans les réponses, ni l'appareil, ni l'adresse ; la participation ne porte que la date (jour de
--   l'établissement), les réponses que la date d'écriture et un numéro de lot (écriture différée et mélangée par le service).
-- * Aucune clé étrangère ne relie la participation aux réponses, directement ou par une table tierce.
-- * `ent_frm_export` : journal des exports de résultats (ajout seul, jamais de contenu).
-- * `ent_frm_formulaire` : `texte_libre_anonyme` (réglage du sondage, verrouillé à la publication) et `resultats_publies_le`
--   (publication des agrégats aux répondants, FRM-198).

-- 1. Confidentialité « anonyme » ---------------------------------------------------------------------------------------------

ALTER TABLE ent_frm_formulaire DROP CONSTRAINT IF EXISTS ent_frm_formulaire_confidentialite_check;
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_frm_formulaire_confidentialite_fo4_chk') THEN
        ALTER TABLE ent_frm_formulaire ADD CONSTRAINT ent_frm_formulaire_confidentialite_fo4_chk
            CHECK (confidentialite IN ('nominatif', 'confidentiel', 'anonyme'));
    END IF;
END $$;

ALTER TABLE ent_frm_formulaire ADD COLUMN IF NOT EXISTS texte_libre_anonyme BOOLEAN NOT NULL DEFAULT false;
ALTER TABLE ent_frm_formulaire ADD COLUMN IF NOT EXISTS resultats_publies_le TIMESTAMPTZ;
ALTER TABLE ent_frm_formulaire ADD COLUMN IF NOT EXISTS resultats_publies_par UUID;
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_frm_formulaire_anonyme_chk') THEN
        -- Un sondage anonyme : ni destinataire confidentiel, ni santé ; le texte libre ne se règle que sur un sondage anonyme ;
        -- les résultats ne se publient qu'une fois le formulaire publié.
        ALTER TABLE ent_frm_formulaire ADD CONSTRAINT ent_frm_formulaire_anonyme_chk CHECK (
            (confidentialite = 'anonyme' OR texte_libre_anonyme = false)
            AND (resultats_publies_le IS NULL) = (resultats_publies_par IS NULL)
            AND (resultats_publies_le IS NULL OR publie_le IS NOT NULL));
    END IF;
END $$;

-- Le texte libre d'un sondage anonyme se règle avant la première publication seulement (la promesse faite aux répondants ne
-- change pas en cours de route) ; un sondage ne devient jamais nominatif, ni l'inverse (verrou déjà posé par 2364).
CREATE OR REPLACE FUNCTION ent_frm_formulaire_fo4_garde() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF ent_frm_purge() THEN
        RETURN NEW;
    END IF;
    IF OLD.publie_le IS NOT NULL AND NEW.texte_libre_anonyme IS DISTINCT FROM OLD.texte_libre_anonyme THEN
        RAISE EXCEPTION 'ent_frm_formulaire : le texte libre d''un sondage anonyme ne change plus après la publication'
            USING ERRCODE = '42501';
    END IF;
    IF OLD.confidentialite = 'anonyme' AND NEW.confidentialite IS DISTINCT FROM OLD.confidentialite THEN
        RAISE EXCEPTION 'ent_frm_formulaire : un sondage anonyme ne devient pas nominatif' USING ERRCODE = '42501';
    END IF;
    IF NEW.confidentialite = 'anonyme' AND OLD.confidentialite IS DISTINCT FROM 'anonyme' THEN
        RAISE EXCEPTION 'ent_frm_formulaire : un formulaire nominatif ne devient pas anonyme' USING ERRCODE = '42501';
    END IF;
    RETURN NEW;
END $$;
DROP TRIGGER IF EXISTS ent_frm_formulaire_fo4_garde ON ent_frm_formulaire;
CREATE TRIGGER ent_frm_formulaire_fo4_garde BEFORE UPDATE ON ent_frm_formulaire
    FOR EACH ROW EXECUTE FUNCTION ent_frm_formulaire_fo4_garde();

-- Nouveaux actes du journal (le journal ne porte jamais de réponse ; un lot anonyme ne porte que son effectif).
ALTER TABLE ent_frm_journal DROP CONSTRAINT IF EXISTS ent_frm_journal_acte_check;
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_frm_journal_acte_fo4_chk') THEN
        ALTER TABLE ent_frm_journal ADD CONSTRAINT ent_frm_journal_acte_fo4_chk CHECK (acte IN (
            'cree', 'modele', 'modifie', 'soumis', 'valide', 'refuse_validation', 'publie', 'version', 'correction', 'prolonge',
            'clos', 'rouvert', 'archive', 'duplique', 'co_auteur', 'supprime', 'reponse',
            'texte_libre', 'lot_anonyme', 'resultats_publies', 'resultats_retires', 'export'));
    END IF;
END $$;

-- 2. Participation : qui a participé, sans lien avec la réponse ---------------------------------------------------------------

CREATE TABLE IF NOT EXISTS ent_frm_participation (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    formulaire_id UUID NOT NULL,
    user_id UUID NOT NULL,
    -- Jour de l'établissement seulement : aucune heure, pour ne pas corréler avec une écriture de réponse.
    participe_le DATE NOT NULL,
    PRIMARY KEY (formulaire_id, user_id),
    CONSTRAINT ent_frm_participation_formulaire_cfk FOREIGN KEY (etablissement_id, formulaire_id)
        REFERENCES ent_frm_formulaire (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_frm_participation_user_idx ON ent_frm_participation (etablissement_id, user_id);

-- 3. Réponses anonymes : aucune colonne d'identité, aucune clé vers la participation ---------------------------------------------

CREATE TABLE IF NOT EXISTS ent_frm_soumission_anonyme (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    formulaire_id UUID NOT NULL,
    version_id UUID NOT NULL,
    lot_numero INTEGER NOT NULL CHECK (lot_numero >= 1),
    ecrit_le DATE NOT NULL,
    CONSTRAINT ent_frm_soumission_anonyme_version_uq UNIQUE (etablissement_id, version_id, id),
    CONSTRAINT ent_frm_soumission_anonyme_version_cfk FOREIGN KEY (etablissement_id, formulaire_id, version_id)
        REFERENCES ent_frm_version (etablissement_id, formulaire_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_frm_soumission_anonyme_formulaire_idx
    ON ent_frm_soumission_anonyme (etablissement_id, formulaire_id, version_id);

CREATE TABLE IF NOT EXISTS ent_frm_valeur_anonyme (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    soumission_id UUID NOT NULL,
    version_id UUID NOT NULL,
    question_id UUID NOT NULL,
    option_id UUID,
    ligne_id UUID,
    rang SMALLINT CHECK (rang IS NULL OR rang BETWEEN 1 AND 100),
    valeur_texte TEXT CHECK (valeur_texte IS NULL OR char_length(valeur_texte) <= 4000),
    valeur_nombre NUMERIC,
    valeur_date DATE,
    valeur_heure TIME,
    CONSTRAINT ent_frm_valeur_anonyme_une_seule_chk CHECK (num_nonnulls(valeur_texte, valeur_nombre, valeur_date, valeur_heure) <= 1),
    CONSTRAINT ent_frm_valeur_anonyme_soumission_cfk FOREIGN KEY (etablissement_id, version_id, soumission_id)
        REFERENCES ent_frm_soumission_anonyme (etablissement_id, version_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_frm_valeur_anonyme_question_cfk FOREIGN KEY (etablissement_id, version_id, question_id)
        REFERENCES ent_frm_question (etablissement_id, version_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_frm_valeur_anonyme_option_cfk FOREIGN KEY (etablissement_id, option_id)
        REFERENCES ent_frm_option (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_frm_valeur_anonyme_ligne_cfk FOREIGN KEY (etablissement_id, ligne_id)
        REFERENCES ent_frm_ligne (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_frm_valeur_anonyme_soumission_idx ON ent_frm_valeur_anonyme (etablissement_id, soumission_id);
CREATE INDEX IF NOT EXISTS ent_frm_valeur_anonyme_question_idx ON ent_frm_valeur_anonyme (etablissement_id, question_id);

-- Une valeur anonyme suit les mêmes règles de type que la valeur nominative (même fonction : elle ne lit que la question,
-- l'option et la ligne).
DROP TRIGGER IF EXISTS ent_frm_valeur_anonyme_coherence ON ent_frm_valeur_anonyme;
CREATE TRIGGER ent_frm_valeur_anonyme_coherence BEFORE INSERT ON ent_frm_valeur_anonyme
    FOR EACH ROW EXECUTE FUNCTION ent_frm_valeur_coherence();
DROP TRIGGER IF EXISTS ent_frm_soumission_anonyme_garde ON ent_frm_soumission_anonyme;
CREATE TRIGGER ent_frm_soumission_anonyme_garde BEFORE UPDATE OR DELETE ON ent_frm_soumission_anonyme
    FOR EACH ROW EXECUTE FUNCTION ent_frm_ajout_seul();
DROP TRIGGER IF EXISTS ent_frm_valeur_anonyme_garde ON ent_frm_valeur_anonyme;
CREATE TRIGGER ent_frm_valeur_anonyme_garde BEFORE UPDATE OR DELETE ON ent_frm_valeur_anonyme
    FOR EACH ROW EXECUTE FUNCTION ent_frm_ajout_seul();

-- La participation est en ajout seul : on ne retire pas la trace d'avoir participé (le droit de ne pas être relancé, pas un effacement).
DROP TRIGGER IF EXISTS ent_frm_participation_garde ON ent_frm_participation;
CREATE TRIGGER ent_frm_participation_garde BEFORE UPDATE OR DELETE ON ent_frm_participation
    FOR EACH ROW EXECUTE FUNCTION ent_frm_ajout_seul();

-- 4. Exports de résultats (journal en ajout seul, jamais un contenu) -----------------------------------------------------------

CREATE TABLE IF NOT EXISTS ent_frm_export (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    formulaire_id UUID NOT NULL,
    par_user_id UUID NOT NULL,
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- Colonnes exportées : libellés techniques séparés par des virgules, jamais une valeur de réponse.
    colonnes TEXT NOT NULL CHECK (char_length(colonnes) <= 2000),
    lignes INTEGER NOT NULL CHECK (lignes >= 0),
    CONSTRAINT ent_frm_export_formulaire_cfk FOREIGN KEY (etablissement_id, formulaire_id)
        REFERENCES ent_frm_formulaire (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_frm_export_formulaire_idx ON ent_frm_export (etablissement_id, formulaire_id, le DESC);
DROP TRIGGER IF EXISTS ent_frm_export_garde ON ent_frm_export;
CREATE TRIGGER ent_frm_export_garde BEFORE UPDATE OR DELETE ON ent_frm_export
    FOR EACH ROW EXECUTE FUNCTION ent_frm_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_frm_participation', 'ent_frm_soumission_anonyme', 'ent_frm_valeur_anonyme', 'ent_frm_export']);
