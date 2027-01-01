-- Fiche 41, INT-258 : permission particulière datée (« salle informatique jusqu'à 22 h »), accordée par le CPE et
-- montrée à l'appel de la nuit. L'élève reste attendu. Rejouable et additive.
CREATE TABLE IF NOT EXISTS ent_internat_permission (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL,
    nuit DATE NOT NULL,
    jusqu_a TIME NOT NULL,
    objet TEXT NOT NULL CHECK (char_length(objet) BETWEEN 3 AND 120),
    accordee_par_user_id UUID NOT NULL,
    accordee_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    annulee_le TIMESTAMPTZ,
    annulee_par_user_id UUID
);
CREATE INDEX IF NOT EXISTS ent_internat_permission_nuit_idx ON ent_internat_permission (etablissement_id, nuit);
SELECT ent_rls_poser(ARRAY['ent_internat_permission']);
