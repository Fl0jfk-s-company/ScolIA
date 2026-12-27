-- 7562 — Socle 17, lot AN4 : invitations à un événement de l'agenda (PG8).
-- Comptes (familles, personnels) repris de `ent_agenda_participant` ; noms saisis ou importés par le secrétariat
-- (`personne_id` NULL), effacés 60 jours après l'événement. Aucun lien public. Additive et rejouable.
CREATE TABLE IF NOT EXISTS ent_evt_invitation (
    evenement_id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    places INTEGER CHECK (places > 0),
    accompagnants_max SMALLINT NOT NULL DEFAULT 0 CHECK (accompagnants_max BETWEEN 0 AND 20),
    reponse_avant TIMESTAMPTZ,
    message TEXT NOT NULL DEFAULT '' CHECK (length(message) <= 2000),
    etat TEXT NOT NULL DEFAULT 'brouillon' CHECK (etat IN ('brouillon', 'ouverte', 'close')),
    cree_par_user_id UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_evt_invitation_etab_uq UNIQUE (etablissement_id, evenement_id),
    CONSTRAINT ent_evt_invitation_evenement_fk FOREIGN KEY (etablissement_id, evenement_id)
        REFERENCES ent_agenda_evenement (etablissement_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS ent_evt_invite (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    evenement_id UUID NOT NULL,
    personne_id UUID,
    eleve_id UUID,
    nom TEXT CHECK (nom IS NULL OR length(btrim(nom)) BETWEEN 1 AND 120),
    courriel TEXT CHECK (courriel IS NULL OR length(courriel) <= 254),
    etat TEXT NOT NULL DEFAULT 'invite' CHECK (etat IN ('invite', 'vient', 'ne_vient_pas', 'attente')),
    accompagnants SMALLINT NOT NULL DEFAULT 0 CHECK (accompagnants BETWEEN 0 AND 20),
    attente_depuis TIMESTAMPTZ,
    repondu_le TIMESTAMPTZ,
    saisi_par_user_id UUID,
    presents SMALLINT CHECK (presents IS NULL OR presents BETWEEN 0 AND 21),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_evt_invite_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_evt_invite_qui_chk CHECK (personne_id IS NOT NULL OR nom IS NOT NULL),
    CONSTRAINT ent_evt_invite_invitation_fk FOREIGN KEY (etablissement_id, evenement_id)
        REFERENCES ent_evt_invitation (etablissement_id, evenement_id) ON DELETE CASCADE,
    CONSTRAINT ent_evt_invite_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES ent_eleve (etablissement_id, id) ON DELETE SET NULL (eleve_id)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_evt_invite_personne_uq
    ON ent_evt_invite (etablissement_id, evenement_id, personne_id) WHERE personne_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS ent_evt_invite_evenement_idx ON ent_evt_invite (etablissement_id, evenement_id, etat);
CREATE INDEX IF NOT EXISTS ent_evt_invite_personne_idx ON ent_evt_invite (etablissement_id, personne_id);

SELECT ent_rls_poser(ARRAY['ent_evt_invitation', 'ent_evt_invite']);
