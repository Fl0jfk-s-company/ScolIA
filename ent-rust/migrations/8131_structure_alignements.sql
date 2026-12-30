-- Socle 5, STR-58 : barrettes (cours qui doivent avoir lieu en même temps). Additif et idempotent.
CREATE TABLE IF NOT EXISTS ent_cours_alignement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL REFERENCES ent_annee_scolaire (id),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 120),
    created_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_cours_alignement_libelle_uq
    ON ent_cours_alignement (etablissement_id, annee_id, lower(libelle));

-- Un cours n'appartient qu'à une barrette.
CREATE TABLE IF NOT EXISTS ent_cours_alignement_membre (
    alignement_id UUID NOT NULL REFERENCES ent_cours_alignement (id) ON DELETE CASCADE,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    cours_id UUID NOT NULL REFERENCES ent_cours (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (alignement_id, cours_id)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_cours_alignement_un_cours_uq
    ON ent_cours_alignement_membre (etablissement_id, cours_id);

SELECT public.ent_rls_poser(ARRAY['ent_cours_alignement', 'ent_cours_alignement_membre']);
