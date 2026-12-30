-- Socle 14, AS9 : référentiel du PPMS (plan, zones, points de rassemblement, cellule de crise, annuaire, mallettes,
-- aide à l'évacuation, fiches réflexes, communication).

CREATE TABLE IF NOT EXISTS ent_accueil_ppms (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    rubrique         TEXT NOT NULL,
    nature           TEXT,
    titre            TEXT NOT NULL,
    contenu          TEXT NOT NULL,
    ordre            INTEGER NOT NULL DEFAULT 0,
    modifie_par      UUID NOT NULL REFERENCES ent_user (id),
    modifie_le       TIMESTAMPTZ NOT NULL,
    cree_le          TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_accueil_ppms_rubrique_chk CHECK (rubrique IN
        ('plan', 'zone', 'rassemblement', 'cellule', 'annuaire', 'mallette', 'evacuation', 'fiche_reflexe', 'communication')),
    CONSTRAINT ent_accueil_ppms_nature_chk CHECK (nature IS NULL OR nature IN
        ('incendie', 'intrusion', 'confinement', 'evacuation', 'autre')),
    CONSTRAINT ent_accueil_ppms_titre_chk CHECK (char_length(trim(titre)) BETWEEN 1 AND 120),
    CONSTRAINT ent_accueil_ppms_contenu_chk CHECK (char_length(contenu) <= 4000)
);

CREATE INDEX IF NOT EXISTS ent_accueil_ppms_idx ON ent_accueil_ppms (etablissement_id, rubrique, ordre);

SELECT ent_rls_poser(ARRAY['ent_accueil_ppms']);
