-- Socle 29, lot P11 (POR-180 à POR-186, S-2904) : rappels personnels. Lus et écrits par leur seul auteur, y compris
-- vis-à-vis de la direction ; effacés à la fin de l'année scolaire. Additif et rejouable.
CREATE TABLE IF NOT EXISTS ent_rappel_personnel (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    compte_id UUID NOT NULL REFERENCES ent_user (id) ON DELETE CASCADE,
    texte TEXT NOT NULL CHECK (char_length(btrim(texte)) BETWEEN 1 AND 140),
    echeance_le DATE,
    -- Élève concerné, seulement s'il était dans la portée de l'auteur à la création.
    eleve_id UUID,
    fait_le TIMESTAMPTZ,
    expire_le DATE NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rappel_personnel_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES ent_eleve (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_rappel_personnel_compte_idx ON ent_rappel_personnel (etablissement_id, compte_id);
CREATE INDEX IF NOT EXISTS ent_rappel_personnel_eleve_idx ON ent_rappel_personnel (etablissement_id, eleve_id);
CREATE INDEX IF NOT EXISTS ent_rappel_personnel_expire_idx ON ent_rappel_personnel (etablissement_id, expire_le);

SELECT ent_rls_poser(ARRAY['ent_rappel_personnel']);

-- Seconde barrière : dès qu'un auteur est posé sur la connexion, la base ne montre que ses rappels, même si une
-- requête oublie le filtre. Sans auteur posé (effacement, fusion d'élèves, restauration), la règle ne s'applique pas.
DROP POLICY IF EXISTS ent_rappel_personnel_auteur ON ent_rappel_personnel;
CREATE POLICY ent_rappel_personnel_auteur ON ent_rappel_personnel AS RESTRICTIVE
    USING (nullif(current_setting('ent.acteur_id', true), '') IS NULL
           OR compte_id = nullif(current_setting('ent.acteur_id', true), '')::uuid)
    WITH CHECK (nullif(current_setting('ent.acteur_id', true), '') IS NULL
           OR compte_id = nullif(current_setting('ent.acteur_id', true), '')::uuid);
