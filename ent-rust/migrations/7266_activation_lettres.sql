-- Socle 28, lot MS6 (suite) : trace durable des invitations, fermeture de celles restées sans suite (S-569), lettres d'activation
-- imprimées (MSE-286, R-MSE44) et séances d'activation en classe (MSE-291). Additif et rejouable.

-- Les liens d'activation sont effacés un jour après leur expiration : la date de la première invitation (relances à trois et dix jours)
-- et de la dernière (fermeture) vit donc sur le compte.
ALTER TABLE ent_user ADD COLUMN IF NOT EXISTS premiere_invitation_le TIMESTAMPTZ;
ALTER TABLE ent_user ADD COLUMN IF NOT EXISTS derniere_invitation_le TIMESTAMPTZ;

CREATE OR REPLACE FUNCTION ent_user_invitation_datee() RETURNS trigger LANGUAGE plpgsql
SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    UPDATE ent_user
       SET premiere_invitation_le = least(coalesce(premiere_invitation_le, NEW.created_at), NEW.created_at),
           derniere_invitation_le = greatest(coalesce(derniere_invitation_le, NEW.created_at), NEW.created_at)
     WHERE id = NEW.user_id AND activation_attendue;
    RETURN NULL;
END $$;
DROP TRIGGER IF EXISTS ent_user_invitation_datee_tg ON ent_password_reset;
CREATE TRIGGER ent_user_invitation_datee_tg AFTER INSERT ON ent_password_reset
    FOR EACH ROW EXECUTE FUNCTION ent_user_invitation_datee();

UPDATE ent_user u SET premiere_invitation_le = r.premiere, derniere_invitation_le = r.derniere
  FROM (SELECT user_id, min(created_at) AS premiere, max(created_at) AS derniere FROM ent_password_reset GROUP BY user_id) r
 WHERE r.user_id = u.id AND u.activation_attendue AND u.premiere_invitation_le IS NULL;

-- S-569 : une invitation restée sans suite se ferme après ce nombre de jours ; 0 : jamais.
ALTER TABLE mes_reglage ADD COLUMN IF NOT EXISTS invitations_jours SMALLINT NOT NULL DEFAULT 60;
ALTER TABLE mes_reglage DROP CONSTRAINT IF EXISTS mes_reglage_invitations_jours_chk;
ALTER TABLE mes_reglage ADD CONSTRAINT mes_reglage_invitations_jours_chk CHECK (invitations_jours = 0 OR invitations_jours BETWEEN 15 AND 365);

-- Invitation fermée : « mot de passe oublié » n'active plus ce compte. Une nouvelle invitation, plus récente, la rouvre d'elle-même ;
-- la personne reste au dossier.
CREATE TABLE IF NOT EXISTS mes_activation_fermee (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    compte_id UUID NOT NULL REFERENCES ent_user (id) ON DELETE CASCADE,
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, compte_id)
);

-- Séance d'activation en classe : vingt minutes, code affiché au tableau. Seule l'empreinte du code est gardée.
CREATE TABLE IF NOT EXISTS mes_seance_activation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    classe_id UUID NOT NULL,
    code_empreinte TEXT NOT NULL CHECK (code_empreinte ~ '^[0-9a-f]{64}$'),
    ouverte_par UUID NOT NULL REFERENCES ent_user (id),
    ouverte_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    expire_le TIMESTAMPTZ NOT NULL,
    fermee_le TIMESTAMPTZ,
    CONSTRAINT mes_seance_activation_uk UNIQUE (etablissement_id, id),
    CONSTRAINT mes_seance_activation_duree_chk CHECK (expire_le > ouverte_le AND expire_le <= ouverte_le + interval '1 hour'),
    CONSTRAINT mes_seance_activation_classe_fk FOREIGN KEY (etablissement_id, classe_id)
        REFERENCES ent_classe (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS mes_seance_activation_classe_idx ON mes_seance_activation (etablissement_id, classe_id, expire_le DESC);

-- Lettre d'activation : le code imprimé ne suffit jamais seul (R-MSE44). Il est complété par un code envoyé à une coordonnée vérifiée,
-- ou par le code d'une séance en classe. Aucun code en clair.
CREATE TABLE IF NOT EXISTS mes_lettre_activation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    compte_id UUID NOT NULL REFERENCES ent_user (id) ON DELETE CASCADE,
    code_empreinte TEXT NOT NULL CHECK (code_empreinte ~ '^[0-9a-f]{64}$'),
    emise_par UUID NOT NULL REFERENCES ent_user (id),
    emise_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    expire_le TIMESTAMPTZ NOT NULL,
    annulee_le TIMESTAMPTZ,
    utilisee_le TIMESTAMPTZ,
    -- Activation faite en classe.
    seance_id UUID,
    confirmation_empreinte TEXT CHECK (confirmation_empreinte IS NULL OR confirmation_empreinte ~ '^[0-9a-f]{64}$'),
    confirmation_expire_le TIMESTAMPTZ,
    envois SMALLINT NOT NULL DEFAULT 0 CHECK (envois BETWEEN 0 AND 5),
    essais SMALLINT NOT NULL DEFAULT 0 CHECK (essais BETWEEN 0 AND 10),
    CONSTRAINT mes_lettre_activation_code_uk UNIQUE (etablissement_id, code_empreinte),
    CONSTRAINT mes_lettre_activation_confirmation_chk CHECK ((confirmation_empreinte IS NULL) = (confirmation_expire_le IS NULL)),
    CONSTRAINT mes_lettre_activation_seance_fk FOREIGN KEY (etablissement_id, seance_id)
        REFERENCES mes_seance_activation (etablissement_id, id)
);
CREATE UNIQUE INDEX IF NOT EXISTS mes_lettre_activation_valable_uq ON mes_lettre_activation (etablissement_id, compte_id)
    WHERE annulee_le IS NULL;
CREATE INDEX IF NOT EXISTS mes_lettre_activation_seance_idx ON mes_lettre_activation (etablissement_id, seance_id) WHERE seance_id IS NOT NULL;

SELECT ent_rls_poser(ARRAY['mes_activation_fermee', 'mes_seance_activation', 'mes_lettre_activation']);

-- Règle T1 : la garde du journal (7262) fixe elle aussi son chemin de recherche.
ALTER FUNCTION mes_journal_immuable() SET search_path = pg_catalog, public, pg_temp;
