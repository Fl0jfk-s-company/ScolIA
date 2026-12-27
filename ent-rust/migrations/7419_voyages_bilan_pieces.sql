-- 7419 — Socle 42, lot V11 (hors argent) : pièces du bilan pédagogique (conception 42 §12.6, §21.3 ; V11a « photos consenties et pièces »).
-- Le porteur joint au bilan, sortie `rentree` seulement, des pièces (PDF, images) : le fichier est au magasin d'objets, jamais en base.
-- Une image porte le marquage INTERNE des élèves visibles ; elle n'est montrée que si chacun a un droit à l'image effectif (comme le
-- journal de voyage). Un PDF exige la déclaration « sans donnée d'élève ». Détruites par la catégorie de conservation `dossier`.
-- Additive et rejouable. RLS posée.

CREATE TABLE IF NOT EXISTS ent_sortie_bilan_piece (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sortie_id UUID NOT NULL,
    cle_objet TEXT NOT NULL CHECK (length(cle_objet) BETWEEN 1 AND 300),
    nom TEXT NOT NULL CHECK (length(nom) BETWEEN 1 AND 200),
    mime TEXT NOT NULL CHECK (mime IN ('application/pdf', 'image/png', 'image/jpeg', 'image/webp')),
    taille INTEGER NOT NULL CHECK (taille > 0),
    sha256 TEXT NOT NULL CHECK (sha256 ~ '^[0-9a-f]{64}$'),
    -- Déclaration du porteur : la pièce ne montre aucun élève identifiable (obligatoire sans marquage).
    aucun_eleve_identifiable BOOLEAN NOT NULL DEFAULT false,
    depose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    depose_par_user_id UUID NOT NULL,
    retire_le TIMESTAMPTZ,
    retire_par_user_id UUID,
    CONSTRAINT ent_sortie_bilan_piece_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_sortie_bilan_piece_retrait_chk CHECK ((retire_le IS NULL) = (retire_par_user_id IS NULL)),
    CONSTRAINT ent_sortie_bilan_piece_sortie_fk FOREIGN KEY (etablissement_id, sortie_id)
        REFERENCES ent_sortie (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_sortie_bilan_piece_sortie_idx
    ON ent_sortie_bilan_piece (etablissement_id, sortie_id, depose_le);

-- Marquage des élèves visibles sur une image : INTERNE, effacé au retrait de la pièce.
CREATE TABLE IF NOT EXISTS ent_sortie_bilan_piece_eleve (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    piece_id UUID NOT NULL,
    eleve_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sortie_bilan_piece_eleve_uq UNIQUE (piece_id, eleve_id),
    CONSTRAINT ent_sortie_bilan_piece_eleve_piece_fk FOREIGN KEY (etablissement_id, piece_id)
        REFERENCES ent_sortie_bilan_piece (etablissement_id, id),
    CONSTRAINT ent_sortie_bilan_piece_eleve_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES ent_eleve (etablissement_id, id)
);

SELECT ent_rls_poser(ARRAY['ent_sortie_bilan_piece', 'ent_sortie_bilan_piece_eleve']);
