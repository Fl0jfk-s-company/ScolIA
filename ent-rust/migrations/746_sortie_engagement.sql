-- Socle 42, lot VE-A : engagement des familles dans leur espace famille (cheminement de la branche main, circuit
-- « v2 », reporté dans ENT : pas de lien public, chaque titulaire de l'autorité parentale agit depuis son compte).
-- Une invitation par (participant, titulaire avec compte) : suivi de l'envoi, de l'ouverture et de la décision, et
-- empreinte de ce qui a été montré. La décision elle-même est écrite par le moteur d'exigences (V1,
-- `voyages_autorisation_decision_recue`). Aucun texte libre, aucune coordonnée.
CREATE TABLE IF NOT EXISTS ent_sortie_invitation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    sortie_id UUID NOT NULL,
    participant_id UUID NOT NULL,
    personne_id UUID NOT NULL,
    envoyee_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    ouverte_le TIMESTAMPTZ,
    revoque_le TIMESTAMPTZ,
    decision TEXT CHECK (decision IS NULL OR decision IN ('accepte', 'refuse')),
    signee_le TIMESTAMPTZ,
    vue_sha256 TEXT CHECK (vue_sha256 IS NULL OR vue_sha256 ~ '^[0-9a-f]{64}$'),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par_user_id UUID,
    CONSTRAINT ent_sortie_invitation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_sortie_invitation_sortie_fk FOREIGN KEY (etablissement_id, sortie_id)
        REFERENCES ent_sortie (etablissement_id, id),
    CONSTRAINT ent_sortie_invitation_participant_fk FOREIGN KEY (etablissement_id, participant_id)
        REFERENCES ent_sortie_participant (etablissement_id, id),
    CONSTRAINT ent_sortie_invitation_personne_fk FOREIGN KEY (etablissement_id, personne_id)
        REFERENCES ent_personne (etablissement_id, id),
    CONSTRAINT ent_sortie_invitation_signee_ck CHECK ((decision IS NULL) = (signee_le IS NULL))
);
-- Une seule invitation active par (participant, titulaire).
CREATE UNIQUE INDEX IF NOT EXISTS ent_sortie_invitation_active_uq
    ON ent_sortie_invitation (etablissement_id, participant_id, personne_id) WHERE revoque_le IS NULL;
CREATE INDEX IF NOT EXISTS ent_sortie_invitation_sortie_idx
    ON ent_sortie_invitation (etablissement_id, sortie_id);
CREATE INDEX IF NOT EXISTS ent_sortie_invitation_personne_idx
    ON ent_sortie_invitation (etablissement_id, personne_id) WHERE revoque_le IS NULL;

SELECT ent_rls_poser(ARRAY['ent_sortie_invitation']);
