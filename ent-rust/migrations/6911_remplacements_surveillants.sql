-- 6911 — Remplacements de surveillants : une demande (jour, créneaux), des personnes prévenues, leurs réponses
-- créneau par créneau et la personne retenue pour chacun. Additive et rejouable.
CREATE TABLE IF NOT EXISTS ent_rsv_demande (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    jour DATE NOT NULL,
    remplace TEXT NOT NULL CHECK (length(remplace) BETWEEN 1 AND 120),
    mission TEXT NOT NULL CHECK (length(mission) BETWEEN 1 AND 200),
    lieu TEXT CHECK (lieu IS NULL OR length(lieu) <= 120),
    limite TIMESTAMPTZ NOT NULL,
    etat TEXT NOT NULL DEFAULT 'ouverte' CHECK (etat IN ('ouverte', 'close', 'annulee')),
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_rsv_demande_etab_id_uq UNIQUE (etablissement_id, id)
);
CREATE TABLE IF NOT EXISTS ent_rsv_creneau (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    demande_id UUID NOT NULL,
    debut TIME NOT NULL,
    fin TIME NOT NULL,
    retenu_user_id UUID,
    CONSTRAINT ent_rsv_creneau_duree_chk CHECK (fin > debut),
    CONSTRAINT ent_rsv_creneau_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_rsv_creneau_demande_fk FOREIGN KEY (etablissement_id, demande_id)
        REFERENCES ent_rsv_demande (etablissement_id, id) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS ent_rsv_invitation (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    demande_id UUID NOT NULL,
    user_id UUID NOT NULL,
    PRIMARY KEY (etablissement_id, demande_id, user_id),
    CONSTRAINT ent_rsv_invitation_demande_fk FOREIGN KEY (etablissement_id, demande_id)
        REFERENCES ent_rsv_demande (etablissement_id, id) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS ent_rsv_reponse (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    creneau_id UUID NOT NULL,
    user_id UUID NOT NULL,
    disponible BOOLEAN NOT NULL,
    repondu_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, creneau_id, user_id),
    CONSTRAINT ent_rsv_reponse_creneau_fk FOREIGN KEY (etablissement_id, creneau_id)
        REFERENCES ent_rsv_creneau (etablissement_id, id) ON DELETE CASCADE
);

SELECT ent_rls_poser(ARRAY['ent_rsv_demande', 'ent_rsv_creneau', 'ent_rsv_invitation', 'ent_rsv_reponse']);
