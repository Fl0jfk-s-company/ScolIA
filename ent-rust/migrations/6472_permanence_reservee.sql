-- Socle 12 : ouvrir une permanence ou une étude avec des élèves qu'on ne suit pas est réservé à la vie scolaire et à qui
-- l'établissement a donné le droit d'appel. Case décochable activité par activité. L'accompagnement reste aux professeurs.
ALTER TABLE ent_asd_activite_appelee
    ADD COLUMN IF NOT EXISTS reserve_vie_scolaire BOOLEAN NOT NULL DEFAULT true;
