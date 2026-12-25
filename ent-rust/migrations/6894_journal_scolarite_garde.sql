-- ent_rep_journal est en ajout seul. Seules passent la disparition d'un élève (cascade) et la purge volontaire
-- d'un établissement (`SET LOCAL ent.purge_etablissement = 'on'`, jamais posé par l'application).
CREATE OR REPLACE FUNCTION ent_rep_journal_garde() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF current_setting('ent.purge_etablissement', true) = 'on' THEN
        RETURN CASE WHEN TG_OP = 'TRUNCATE' THEN NULL ELSE OLD END;
    END IF;
    IF TG_OP = 'DELETE' AND OLD.eleve_id IS NOT NULL
       AND NOT EXISTS (SELECT 1 FROM ent_eleve e WHERE e.id = OLD.eleve_id) THEN
        RETURN OLD;
    END IF;
    RAISE EXCEPTION 'ent_rep_journal : journal en ajout seul' USING ERRCODE = '42501';
END $$;
DROP TRIGGER IF EXISTS ent_rep_journal_garde ON ent_rep_journal;
CREATE TRIGGER ent_rep_journal_garde BEFORE UPDATE OR DELETE ON ent_rep_journal
    FOR EACH ROW EXECUTE FUNCTION ent_rep_journal_garde();
DROP TRIGGER IF EXISTS ent_rep_journal_garde_vidage ON ent_rep_journal;
CREATE TRIGGER ent_rep_journal_garde_vidage BEFORE TRUNCATE ON ent_rep_journal
    FOR EACH STATEMENT EXECUTE FUNCTION ent_rep_journal_garde();
