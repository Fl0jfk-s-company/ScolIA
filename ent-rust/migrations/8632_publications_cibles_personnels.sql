-- 8632 — Socle 17, lot AN9 (ANN-177) : viser les personnels par mission ou par équipe (socle 6).
ALTER TABLE public.ent_pub_audience_critere
    ADD COLUMN IF NOT EXISTS mission_type_id UUID REFERENCES public.ent_mission_type (id) ON DELETE RESTRICT,
    ADD COLUMN IF NOT EXISTS equipe_id UUID;

ALTER TABLE public.ent_pub_audience_critere DROP CONSTRAINT IF EXISTS ent_pub_critere_equipe_fk;
ALTER TABLE public.ent_pub_audience_critere ADD CONSTRAINT ent_pub_critere_equipe_fk
    FOREIGN KEY (etablissement_id, equipe_id) REFERENCES public.ent_equipe (etablissement_id, id) ON DELETE RESTRICT;

ALTER TABLE public.ent_pub_audience_critere DROP CONSTRAINT IF EXISTS ent_pub_critere_type_chk;
ALTER TABLE public.ent_pub_audience_critere ADD CONSTRAINT ent_pub_critere_type_chk CHECK (type IN
    ('etablissement', 'niveau', 'classe', 'groupe', 'demi_pensionnaires', 'internes', 'externes',
     'enseignants', 'vie_scolaire', 'administratifs', 'direction', 'sante', 'autres_personnels', 'mission', 'equipe'));

ALTER TABLE public.ent_pub_audience_critere DROP CONSTRAINT IF EXISTS ent_pub_critere_colonne_chk;
ALTER TABLE public.ent_pub_audience_critere ADD CONSTRAINT ent_pub_critere_colonne_chk CHECK (
    ((type IN ('etablissement', 'demi_pensionnaires', 'internes', 'externes',
               'enseignants', 'vie_scolaire', 'administratifs', 'direction', 'sante', 'autres_personnels')
         AND niveau_id IS NULL AND classe_id IS NULL AND groupe_id IS NULL
         AND mission_type_id IS NULL AND equipe_id IS NULL)
     OR (type = 'niveau' AND niveau_id IS NOT NULL AND classe_id IS NULL AND groupe_id IS NULL
         AND mission_type_id IS NULL AND equipe_id IS NULL)
     OR (type = 'classe' AND classe_id IS NOT NULL AND niveau_id IS NULL AND groupe_id IS NULL
         AND mission_type_id IS NULL AND equipe_id IS NULL)
     OR (type = 'groupe' AND groupe_id IS NOT NULL AND niveau_id IS NULL AND classe_id IS NULL
         AND mission_type_id IS NULL AND equipe_id IS NULL)
     OR (type = 'mission' AND mission_type_id IS NOT NULL AND niveau_id IS NULL AND classe_id IS NULL
         AND groupe_id IS NULL AND equipe_id IS NULL)
     OR (type = 'equipe' AND equipe_id IS NOT NULL AND niveau_id IS NULL AND classe_id IS NULL
         AND groupe_id IS NULL AND mission_type_id IS NULL)));
