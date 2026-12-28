-- 7216 — Socle 19, lot AG6 : le journal de l'agenda trace aussi les séances (lien public, répartition,
-- export des inscrits). Rejouable.

ALTER TABLE ent_agenda_journal DROP CONSTRAINT IF EXISTS ent_agenda_journal_objet_check;
ALTER TABLE ent_agenda_journal ADD CONSTRAINT ent_agenda_journal_objet_check
    CHECK (objet IN ('evenement', 'serie', 'type', 'session'));
