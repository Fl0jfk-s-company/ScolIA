-- 6933 — Sorties : fichiers joints au dossier (programme, liste, document, programme chauffeur).
-- Le fichier est dans le magasin d'objets (clé opaque, empreinte au registre `ent_objet`), jamais d'URL
-- publique. Un retrait ne supprime rien : la ligne garde qui l'a retiré et quand.

CREATE TABLE IF NOT EXISTS ent_sortie_piece_jointe (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sortie_id UUID NOT NULL,
    categorie TEXT NOT NULL CHECK (categorie IN ('programme', 'liste', 'document', 'chauffeur')),
    cle_objet TEXT NOT NULL CHECK (length(cle_objet) BETWEEN 1 AND 300),
    nom TEXT NOT NULL CHECK (length(nom) BETWEEN 1 AND 200),
    mime TEXT NOT NULL CHECK (length(mime) BETWEEN 3 AND 120),
    taille INTEGER NOT NULL CHECK (taille > 0),
    sha256 TEXT NOT NULL CHECK (sha256 ~ '^[0-9a-f]{64}$'),
    ajoute_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    ajoute_par_user_id UUID NOT NULL,
    retire_le TIMESTAMPTZ,
    retire_par_user_id UUID,
    CONSTRAINT ent_sortie_piece_jointe_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_sortie_piece_jointe_sortie_fk FOREIGN KEY (etablissement_id, sortie_id)
        REFERENCES ent_sortie (etablissement_id, id),
    CONSTRAINT ent_sortie_piece_jointe_retrait_chk CHECK ((retire_le IS NULL) = (retire_par_user_id IS NULL))
);
CREATE INDEX IF NOT EXISTS ent_sortie_piece_jointe_sortie_idx
    ON ent_sortie_piece_jointe (etablissement_id, sortie_id, ajoute_le) WHERE retire_le IS NULL;

SELECT ent_rls_poser(ARRAY['ent_sortie_piece_jointe']);
