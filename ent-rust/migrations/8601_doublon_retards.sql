-- Socle 28, lot MS7 (§6.5) : le comparateur de l'année de doublon compare aussi les retards.
ALTER TABLE rep_doublon_depot DROP CONSTRAINT IF EXISTS rep_doublon_depot_domaine_check;
ALTER TABLE rep_doublon_depot ADD CONSTRAINT rep_doublon_depot_domaine_check
    CHECK (domaine IN ('effectifs', 'absences', 'retards', 'moyennes'));
