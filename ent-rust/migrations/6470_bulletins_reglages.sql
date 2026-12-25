-- Bulletins réglables (audit « bulletins et documents » du 2026-12-23, partie 2).
--
-- Le contenu du bulletin se choisit par type de classe (collège, lycée général et technologique, lycée
-- professionnel, post-bac), une fois, et reste d'une année sur l'autre. Sans ligne, les valeurs par défaut du code
-- s'appliquent : tout fonctionne sans rien régler. La présentation choisie est figée dans chaque bulletin généré
-- (`ent_bulletin.contenu`) : changer un réglage ne modifie jamais un bulletin déjà produit.
-- Additive et rejouable ; colonnes typées, aucun contenu semi-structuré (D-036, E5).

CREATE TABLE IF NOT EXISTS ent_bul_reglage (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    type_classe TEXT NOT NULL CHECK (type_classe IN ('college', 'lycee_gt', 'lycee_pro', 'post_bac')),
    sans_note BOOLEAN NOT NULL,
    regrouper_par_pole BOOLEAN NOT NULL,
    nom_professeur BOOLEAN NOT NULL,
    professeur_principal BOOLEAN NOT NULL,
    coefficients BOOLEAN NOT NULL,
    moyenne_classe BOOLEAN NOT NULL,
    min_max BOOLEAN NOT NULL,
    moyenne_generale BOOLEAN NOT NULL,
    rang BOOLEAN NOT NULL,
    evolution BOOLEAN NOT NULL,
    absences BOOLEAN NOT NULL,
    retards BOOLEAN NOT NULL,
    appreciation_generale BOOLEAN NOT NULL,
    mentions BOOLEAN NOT NULL,
    mises_en_garde BOOLEAN NOT NULL,
    competences BOOLEAN NOT NULL,
    projets BOOLEAN NOT NULL,
    stages BOOLEAN NOT NULL,
    attestations BOOLEAN NOT NULL,
    -- Les accompagnements (PAP, PPS) peuvent révéler une donnée de santé : décochés tant que l'établissement ne les demande pas.
    accompagnements BOOLEAN NOT NULL,
    avis_orientation TEXT NOT NULL CHECK (avis_orientation IN ('jamais', 'derniere', 'toutes')),
    signataire TEXT NOT NULL CHECK (length(signataire) <= 200),
    phrase_pied TEXT NOT NULL CHECK (length(phrase_pied) <= 200),
    version INT NOT NULL DEFAULT 1 CHECK (version >= 1),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_par UUID NOT NULL,
    PRIMARY KEY (etablissement_id, type_classe)
);

-- Seules les matières qui s'écartent du défaut (affichée avec sa moyenne, ordre alphabétique) ont une ligne.
CREATE TABLE IF NOT EXISTS ent_bul_reglage_matiere (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    type_classe TEXT NOT NULL CHECK (type_classe IN ('college', 'lycee_gt', 'lycee_pro', 'post_bac')),
    matiere_id UUID NOT NULL,
    affichage TEXT NOT NULL CHECK (affichage IN ('moyenne', 'sans_moyenne', 'masquee')),
    ordre INT CHECK (ordre IS NULL OR ordre BETWEEN 0 AND 999),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, type_classe, matiere_id),
    CONSTRAINT ent_bul_reglage_matiere_fk FOREIGN KEY (matiere_id, etablissement_id)
        REFERENCES ent_matiere (id, etablissement_id) ON DELETE CASCADE
);

-- Correction à la main : le type d'une classe se déduit de son niveau, sauf ligne ci-dessous.
CREATE TABLE IF NOT EXISTS ent_bul_reglage_classe (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    classe_id UUID NOT NULL REFERENCES ent_classe (id) ON DELETE CASCADE,
    type_classe TEXT NOT NULL CHECK (type_classe IN ('college', 'lycee_gt', 'lycee_pro', 'post_bac')),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, classe_id)
);

SELECT ent_rls_poser(ARRAY['ent_bul_reglage', 'ent_bul_reglage_matiere', 'ent_bul_reglage_classe']);
