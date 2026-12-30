-- Socle 11, lot MB12 (plage 2220–2239) : durée d'inactivité d'une session sur un appareil partagé (S-1106).
ALTER TABLE ent_mob_politique
    ADD COLUMN IF NOT EXISTS poste_partage_min SMALLINT NOT NULL DEFAULT 15 CHECK (poste_partage_min BETWEEN 5 AND 120);
