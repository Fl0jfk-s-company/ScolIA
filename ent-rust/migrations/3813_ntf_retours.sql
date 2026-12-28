-- Socle 8, lots N5 et N6 : retours des fournisseurs (simulés tant qu'aucun compte n'existe), oppositions (STOP,
-- désabonnement, rebond), SMS entrants, suspension d'un canal, segments des SMS. Aucune destination en clair dans les
-- oppositions ni les retours : une empreinte. Rejouable.

CREATE TABLE IF NOT EXISTS ent_ntf_opposition (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    canal TEXT NOT NULL CHECK (canal IN ('sms', 'email')),
    destination_empreinte TEXT NOT NULL CHECK (destination_empreinte ~ '^[0-9a-f]{64}$'),
    source TEXT NOT NULL CHECK (source IN ('stop', 'desabonnement', 'plainte', 'rebond')),
    posee_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    levee_le TIMESTAMPTZ,
    levee_par UUID
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_ntf_opposition_active_uq
    ON ent_ntf_opposition (etablissement_id, canal, destination_empreinte, source) WHERE levee_le IS NULL;

CREATE TABLE IF NOT EXISTS ent_ntf_retour (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    canal TEXT NOT NULL CHECK (canal IN ('sms', 'email')),
    reference TEXT NOT NULL CHECK (length(reference) BETWEEN 1 AND 200),
    type_retour TEXT NOT NULL
        CHECK (type_retour IN ('remis', 'echec', 'rebond_definitif', 'rebond_temporaire', 'plainte')),
    recu_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ntf_retour_uq UNIQUE (etablissement_id, canal, reference, type_retour)
);
CREATE INDEX IF NOT EXISTS ent_ntf_retour_recu_idx ON ent_ntf_retour (etablissement_id, canal, recu_le);

CREATE TABLE IF NOT EXISTS ent_ntf_sms_entrant (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    reference TEXT NOT NULL CHECK (length(reference) BETWEEN 1 AND 200),
    recu_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    expediteur_empreinte TEXT NOT NULL CHECK (expediteur_empreinte ~ '^[0-9a-f]{64}$'),
    expediteur_masque TEXT NOT NULL CHECK (length(expediteur_masque) BETWEEN 1 AND 40),
    personne_id UUID,
    texte TEXT NOT NULL CHECK (length(texte) <= 1000),
    classement TEXT NOT NULL CHECK (classement IN ('stop', 'reprise', 'autre')),
    traite_le TIMESTAMPTZ,
    traite_par UUID,
    CONSTRAINT ent_ntf_sms_entrant_ref_uq UNIQUE (etablissement_id, reference),
    CONSTRAINT ent_ntf_sms_entrant_traite_chk CHECK ((traite_le IS NULL) = (traite_par IS NULL))
);

CREATE TABLE IF NOT EXISTS ent_ntf_canal_suspendu (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    canal TEXT NOT NULL CHECK (canal IN ('sms', 'email', 'push')),
    suspendu_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    suspendu_par UUID NOT NULL,
    PRIMARY KEY (etablissement_id, canal)
);

ALTER TABLE ent_sms_outbox ADD COLUMN IF NOT EXISTS segments SMALLINT NOT NULL DEFAULT 1
    CHECK (segments BETWEEN 0 AND 20);

SELECT ent_rls_poser(ARRAY[
    'ent_ntf_opposition',
    'ent_ntf_retour',
    'ent_ntf_sms_entrant',
    'ent_ntf_canal_suspendu'
]);
