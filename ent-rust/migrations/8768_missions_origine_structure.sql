-- Une mission de professeur principal peut venir de la case « professeur principal » de la structure des cours :
-- l'origine `structure` la distingue des missions posées à la main, que la case ne touche jamais.
ALTER TABLE ent_mission DROP CONSTRAINT IF EXISTS ent_mission_origine_check;
ALTER TABLE ent_mission ADD CONSTRAINT ent_mission_origine_check
    CHECK (origine IN ('saisie', 'delegation', 'import', 'reconduction', 'transfert', 'socle_tiers', 'structure'));
