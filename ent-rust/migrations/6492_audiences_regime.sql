-- EQ019 : viser les demi-pensionnaires, les internes ou les externes (envois et annonces),
-- sans désigner de classe. Rejouable : les contraintes ne sont refaites que si elles manquent.
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_campagne_audience_chk'
                  AND pg_get_constraintdef(oid) NOT LIKE '%demi_pensionnaires%') THEN
        ALTER TABLE ent_campagne DROP CONSTRAINT ent_campagne_audience_chk;
        ALTER TABLE ent_campagne ADD CONSTRAINT ent_campagne_audience_chk CHECK (audience IN
            ('etablissement', 'niveau', 'classe', 'groupe', 'demi_pensionnaires', 'internes', 'externes'));
    END IF;
    IF EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_campagne_cible_chk'
                  AND pg_get_constraintdef(oid) NOT LIKE '%demi_pensionnaires%') THEN
        ALTER TABLE ent_campagne DROP CONSTRAINT ent_campagne_cible_chk;
        ALTER TABLE ent_campagne ADD CONSTRAINT ent_campagne_cible_chk CHECK (
            (audience IN ('etablissement', 'demi_pensionnaires', 'internes', 'externes'))
                = (cardinality(cible_ids) = 0));
    END IF;
    IF EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_pub_critere_type_chk'
                  AND pg_get_constraintdef(oid) NOT LIKE '%demi_pensionnaires%') THEN
        ALTER TABLE ent_pub_audience_critere DROP CONSTRAINT ent_pub_critere_type_chk;
        ALTER TABLE ent_pub_audience_critere ADD CONSTRAINT ent_pub_critere_type_chk CHECK (type IN
            ('etablissement', 'niveau', 'classe', 'groupe', 'demi_pensionnaires', 'internes', 'externes'));
    END IF;
    IF EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_pub_critere_colonne_chk'
                  AND pg_get_constraintdef(oid) NOT LIKE '%demi_pensionnaires%') THEN
        ALTER TABLE ent_pub_audience_critere DROP CONSTRAINT ent_pub_critere_colonne_chk;
        ALTER TABLE ent_pub_audience_critere ADD CONSTRAINT ent_pub_critere_colonne_chk CHECK (
            (type IN ('etablissement', 'demi_pensionnaires', 'internes', 'externes')
                AND niveau_id IS NULL AND classe_id IS NULL AND groupe_id IS NULL)
            OR (type = 'niveau' AND niveau_id IS NOT NULL AND classe_id IS NULL AND groupe_id IS NULL)
            OR (type = 'classe' AND classe_id IS NOT NULL AND niveau_id IS NULL AND groupe_id IS NULL)
            OR (type = 'groupe' AND groupe_id IS NOT NULL AND niveau_id IS NULL AND classe_id IS NULL));
    END IF;
END
$$;
