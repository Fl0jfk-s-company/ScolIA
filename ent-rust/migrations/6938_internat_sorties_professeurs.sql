-- 6938 : sorties de groupe de l'internat, préparation par les professeurs (réglage d'établissement, fermé par défaut).
-- Un professeur ne gère alors que les sorties qu'il a préparées ; la direction reste seule à décider.
ALTER TABLE ent_internat_parametres_vie
    ADD COLUMN IF NOT EXISTS groupe_professeurs_creent BOOLEAN NOT NULL DEFAULT false;
