-- Carte d'assistance de l'assurance ou de la mutuelle, déposée une fois par établissement et ouverte par
-- l'équipe d'une sortie (main : « Carte d'assistance »). Rejouable.
CREATE TABLE IF NOT EXISTS ent_sortie_carte_assistance (
    etablissement_id UUID PRIMARY KEY
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    cle_objet TEXT NOT NULL CHECK (length(cle_objet) BETWEEN 1 AND 300),
    nom TEXT NOT NULL CHECK (length(nom) BETWEEN 1 AND 200),
    mime TEXT NOT NULL CHECK (length(mime) BETWEEN 3 AND 120),
    sha256 TEXT NOT NULL CHECK (sha256 ~ '^[0-9a-f]{64}$'),
    depose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    depose_par_user_id UUID NOT NULL
);

SELECT ent_rls_poser(ARRAY['ent_sortie_carte_assistance']);
