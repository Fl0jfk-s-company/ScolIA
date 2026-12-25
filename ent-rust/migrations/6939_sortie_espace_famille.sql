-- 6939 : page d'information d'une sortie pour les familles (programme, valise, argent à prévoir), pièces demandées et
-- déposées, panier-repas et téléphone donnés par la famille. Fichiers au magasin d'objets, jamais en base.

CREATE TABLE IF NOT EXISTS ent_sortie_info_famille (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sortie_id UUID NOT NULL,
    programme TEXT CHECK (programme IS NULL OR length(programme) <= 4000),
    valise TEXT CHECK (valise IS NULL OR length(valise) <= 4000),
    argent_prevoir TEXT CHECK (argent_prevoir IS NULL OR length(argent_prevoir) <= 1000),
    demander_panier BOOLEAN NOT NULL DEFAULT false,
    demander_telephone BOOLEAN NOT NULL DEFAULT false,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_par_user_id UUID,
    PRIMARY KEY (etablissement_id, sortie_id),
    CONSTRAINT ent_sortie_info_famille_sortie_fk FOREIGN KEY (etablissement_id, sortie_id)
        REFERENCES ent_sortie (etablissement_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS ent_sortie_piece_demandee (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sortie_id UUID NOT NULL,
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 120),
    consigne TEXT CHECK (consigne IS NULL OR length(consigne) <= 500),
    date_limite DATE,
    retiree_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par_user_id UUID,
    CONSTRAINT ent_sortie_piece_demandee_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_sortie_piece_demandee_sortie_fk FOREIGN KEY (etablissement_id, sortie_id)
        REFERENCES ent_sortie (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_sortie_piece_demandee_sortie_idx
    ON ent_sortie_piece_demandee (etablissement_id, sortie_id);

-- Une pièce par (demande, élève) : un nouveau dépôt remplace l'ancien, dont le fichier est détruit.
CREATE TABLE IF NOT EXISTS ent_sortie_piece_depot (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    piece_id UUID NOT NULL,
    participant_id UUID NOT NULL,
    cle_objet TEXT NOT NULL,
    nom TEXT NOT NULL CHECK (length(nom) BETWEEN 1 AND 200),
    mime TEXT NOT NULL,
    taille INTEGER NOT NULL CHECK (taille > 0),
    sha256 TEXT NOT NULL CHECK (sha256 ~ '^[0-9a-f]{64}$'),
    depose_par_user_id UUID NOT NULL,
    depose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_sortie_piece_depot_uq UNIQUE (piece_id, participant_id),
    CONSTRAINT ent_sortie_piece_depot_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_sortie_piece_depot_piece_fk FOREIGN KEY (etablissement_id, piece_id)
        REFERENCES ent_sortie_piece_demandee (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_sortie_piece_depot_participant_fk FOREIGN KEY (etablissement_id, participant_id)
        REFERENCES ent_sortie_participant (etablissement_id, id) ON DELETE CASCADE
);

-- Réponse d'UN compte pour UN enfant : chaque parent donne son téléphone et ne voit que le sien ; le panier retenu est
-- la réponse la plus récente.
CREATE TABLE IF NOT EXISTS ent_sortie_reponse_famille (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    participant_id UUID NOT NULL,
    user_id UUID NOT NULL,
    panier TEXT CHECK (panier IS NULL OR panier IN ('etablissement', 'famille')),
    panier_le TIMESTAMPTZ,
    telephone TEXT CHECK (telephone IS NULL OR length(telephone) BETWEEN 6 AND 25),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, participant_id, user_id),
    CONSTRAINT ent_sortie_reponse_famille_participant_fk FOREIGN KEY (etablissement_id, participant_id)
        REFERENCES ent_sortie_participant (etablissement_id, id) ON DELETE CASCADE
);

SELECT ent_rls_poser(ARRAY['ent_sortie_info_famille', 'ent_sortie_piece_demandee', 'ent_sortie_piece_depot',
                           'ent_sortie_reponse_famille']);
