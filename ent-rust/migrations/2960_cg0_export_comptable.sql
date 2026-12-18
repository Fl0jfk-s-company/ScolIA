-- 2960 — Socle 48, lot CG0 : correctifs de l'export comptable existant (205).
-- KD-01 contenu conservé et re-téléchargeable ; annulation tracée d'un export (R-CG14) ;
-- KD-02 rejets exportables ; KD-03 numérotation continue persistée ; KD-04 comptes par moyen ;
-- KD-05 tiers lisibles ; KD-10 RESTRICT. Idempotent.

-- KD-01 : le fichier rendu est conservé (le contenu de l'export, pas seulement son empreinte).
-- Écart assumé avec 48 §2.3 : le contenu reste en base tant que le socle 7 (objets immuables)
-- n'est pas branché ; `fichier_objet_id` est réservé à ce branchement.
ALTER TABLE ent_fin_export ADD COLUMN IF NOT EXISTS contenu TEXT;
ALTER TABLE ent_fin_export ADD COLUMN IF NOT EXISTS fichier_objet_id UUID;
ALTER TABLE ent_fin_export ADD COLUMN IF NOT EXISTS annule_le TIMESTAMPTZ;
ALTER TABLE ent_fin_export ADD COLUMN IF NOT EXISTS annule_par UUID REFERENCES ent_user (id);
ALTER TABLE ent_fin_export ADD COLUMN IF NOT EXISTS annule_motif TEXT;
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_fin_export_annulation_chk') THEN
        ALTER TABLE ent_fin_export ADD CONSTRAINT ent_fin_export_annulation_chk CHECK (
            (annule_le IS NULL AND annule_par IS NULL AND annule_motif IS NULL)
            OR (annule_le IS NOT NULL AND annule_par IS NOT NULL
                AND length(btrim(annule_motif)) BETWEEN 5 AND 500));
    END IF;
END
$$;

-- Le contenu et l'empreinte d'un export ne changent plus après sa production.
CREATE OR REPLACE FUNCTION ent_fin_export_fige() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF OLD.contenu IS NOT NULL AND NEW.contenu IS DISTINCT FROM OLD.contenu THEN
        RAISE EXCEPTION 'ent_fin_export : contenu figé (re-téléchargement à l''identique)'
            USING ERRCODE = 'restrict_violation';
    END IF;
    IF NEW.empreinte IS DISTINCT FROM OLD.empreinte OR NEW.numero IS DISTINCT FROM OLD.numero
       OR NEW.debut IS DISTINCT FROM OLD.debut OR NEW.fin IS DISTINCT FROM OLD.fin THEN
        RAISE EXCEPTION 'ent_fin_export : numéro, période et empreinte sont figés'
            USING ERRCODE = 'restrict_violation';
    END IF;
    IF OLD.annule_le IS NOT NULL AND NEW.annule_le IS DISTINCT FROM OLD.annule_le THEN
        RAISE EXCEPTION 'ent_fin_export : annulation définitive'
            USING ERRCODE = 'restrict_violation';
    END IF;
    RETURN NEW;
END
$$;
DROP TRIGGER IF EXISTS ent_fin_export_fige_trg ON ent_fin_export;
CREATE TRIGGER ent_fin_export_fige_trg BEFORE UPDATE ON ent_fin_export
    FOR EACH ROW EXECUTE FUNCTION ent_fin_export_fige();

-- Pièces : une pièce annulée peut être ré-exportée ; une pièce active n'est exportée qu'une fois.
ALTER TABLE ent_fin_export_piece ADD COLUMN IF NOT EXISTS annule_le TIMESTAMPTZ;
ALTER TABLE ent_fin_export_piece ADD COLUMN IF NOT EXISTS id UUID NOT NULL DEFAULT gen_random_uuid();
ALTER TABLE ent_fin_export_piece DROP CONSTRAINT IF EXISTS ent_fin_export_piece_pkey;
DO $$
BEGIN
    IF NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_fin_export_piece_id_pk') THEN
        ALTER TABLE ent_fin_export_piece ADD CONSTRAINT ent_fin_export_piece_id_pk PRIMARY KEY (id);
    END IF;
END
$$;
CREATE UNIQUE INDEX IF NOT EXISTS ent_fin_export_piece_active_uq
    ON ent_fin_export_piece (etablissement_id, piece_type, piece_id) WHERE annule_le IS NULL;
CREATE INDEX IF NOT EXISTS ent_fin_export_piece_export_idx
    ON ent_fin_export_piece (etablissement_id, export_id);

-- KD-10 : plus de CASCADE depuis l'export.
ALTER TABLE ent_fin_export_piece DROP CONSTRAINT IF EXISTS ent_fin_export_piece_export_id_fkey;
ALTER TABLE ent_fin_export_piece
    ADD CONSTRAINT ent_fin_export_piece_export_id_fkey
    FOREIGN KEY (export_id) REFERENCES ent_fin_export (id) ON DELETE RESTRICT;

-- La mise à jour `annule_le` d'une pièce n'est permise que pour annuler.
CREATE OR REPLACE FUNCTION ent_fin_export_piece_fige() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF NEW.etablissement_id IS DISTINCT FROM OLD.etablissement_id OR NEW.export_id IS DISTINCT FROM OLD.export_id
       OR NEW.piece_type IS DISTINCT FROM OLD.piece_type OR NEW.piece_id IS DISTINCT FROM OLD.piece_id
       OR (OLD.annule_le IS NOT NULL AND NEW.annule_le IS DISTINCT FROM OLD.annule_le) THEN
        RAISE EXCEPTION 'ent_fin_export_piece : seule l''annulation de l''export peut modifier une pièce'
            USING ERRCODE = 'restrict_violation';
    END IF;
    RETURN NEW;
END
$$;
DROP TRIGGER IF EXISTS ent_fin_export_piece_fige_trg ON ent_fin_export_piece;
CREATE TRIGGER ent_fin_export_piece_fige_trg BEFORE UPDATE ON ent_fin_export_piece
    FOR EACH ROW EXECUTE FUNCTION ent_fin_export_piece_fige();

-- KD-03 : numéro d'écriture continu par (établissement, journal, exercice), persisté.
-- L'exercice est l'année civile de la date d'écriture jusqu'au lot CG1 (exercices réels).
CREATE TABLE IF NOT EXISTS ent_fin_export_compteur (
    etablissement_id UUID NOT NULL,
    journal TEXT NOT NULL CHECK (length(journal) BETWEEN 1 AND 10),
    exercice SMALLINT NOT NULL CHECK (exercice BETWEEN 2000 AND 2200),
    dernier BIGINT NOT NULL DEFAULT 0 CHECK (dernier >= 0),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, journal, exercice)
);

-- KD-05 : tiers lisibles (C000123), portés par le compte débiteur.
CREATE TABLE IF NOT EXISTS ent_fin_tiers (
    etablissement_id UUID NOT NULL,
    compte_id UUID NOT NULL,
    numero TEXT NOT NULL CHECK (numero ~ '^C[0-9]{6}$'),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, compte_id),
    CONSTRAINT ent_fin_tiers_numero_uq UNIQUE (etablissement_id, numero)
);

-- KD-04 : un compte par moyen d'encaissement (chèques à encaisser 5112, caisse 53).
ALTER TABLE ent_fin_parametres ADD COLUMN IF NOT EXISTS compte_cheques TEXT NOT NULL DEFAULT '511200';
ALTER TABLE ent_fin_parametres ADD COLUMN IF NOT EXISTS compte_caisse TEXT NOT NULL DEFAULT '530000';
-- KD-02 : le compte des frais bancaires de rejet (627) reste réservé au lot CG1.

DO $$
DECLARE
    t text;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_fin_export_compteur', 'ent_fin_tiers'] LOOP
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
