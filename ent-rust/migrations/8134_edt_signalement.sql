-- Socle 10, EDT-157 : pendant l'annonce aux personnels (avant la diffusion aux familles), signaler une erreur
-- de son emploi du temps à venir.
CREATE TABLE IF NOT EXISTS ent_edt_signalement (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    version_id UUID NOT NULL,
    auteur_id UUID NOT NULL,
    texte TEXT NOT NULL CHECK (length(btrim(texte)) BETWEEN 1 AND 1000),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    traite_le TIMESTAMPTZ,
    traite_par UUID,
    reponse TEXT CHECK (reponse IS NULL OR length(reponse) <= 1000),
    FOREIGN KEY (version_id, etablissement_id) REFERENCES ent_edt_version (id, etablissement_id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_edt_signalement_version_idx ON ent_edt_signalement (etablissement_id, version_id);

SELECT public.ent_rls_poser(ARRAY['ent_edt_signalement']);
