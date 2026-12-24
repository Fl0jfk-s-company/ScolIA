-- Messagerie entre membres du personnel (`docs/socles/16_MESSAGERIE.md` MSG-134 ; comparaison avec l'application en
-- production : « écrire à un collègue », « salons »). Plage 46xx (messagerie). Rejouable.
--
-- Tables **séparées** de la messagerie avec les familles (`ent_msg*`) : un compte famille ou élève n'a aucun chemin
-- vers elles (aucune participation possible, aucune route ouverte). Un fil famille reste lié à un élève ; une
-- conversation entre collègues n'en porte aucun.

CREATE TABLE IF NOT EXISTS ent_col_reglage (
    etablissement_id UUID PRIMARY KEY
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    -- Qui crée un salon : tout le personnel, ou la direction seule.
    salons_libres BOOLEAN NOT NULL DEFAULT true,
    -- E-mail de secours d'un message non lu (texte neutre), et son délai.
    email_secours BOOLEAN NOT NULL DEFAULT true,
    email_delai_minutes INTEGER NOT NULL DEFAULT 15 CHECK (email_delai_minutes BETWEEN 0 AND 1440),
    -- Durée de conservation des messages (et des salons fermés), en mois.
    conservation_mois INTEGER NOT NULL DEFAULT 12 CHECK (conservation_mois BETWEEN 1 AND 120),
    modifie_par UUID,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS ent_col_conv (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    nature TEXT NOT NULL CHECK (nature IN ('direct', 'salon')),
    nom TEXT NOT NULL DEFAULT '' CHECK (char_length(nom) <= 80),
    description TEXT NOT NULL DEFAULT '' CHECK (char_length(description) <= 500),
    visibilite TEXT NOT NULL DEFAULT 'prive' CHECK (visibilite IN ('tous', 'prive', 'role')),
    role_reserve TEXT CHECK (role_reserve IS NULL OR role_reserve NOT IN ('parent', 'eleve')),
    -- Conversation à deux : les deux comptes, triés (une seule conversation par paire).
    paire TEXT,
    -- Salon « Général », créé d'office, jamais supprimé.
    general BOOLEAN NOT NULL DEFAULT false,
    cree_par UUID REFERENCES ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    dernier_message_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    archive_le TIMESTAMPTZ,
    CONSTRAINT ent_col_conv_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_col_conv_direct_chk CHECK ((nature = 'direct') = (paire IS NOT NULL)),
    CONSTRAINT ent_col_conv_direct_prive_chk CHECK (nature <> 'direct' OR visibilite = 'prive'),
    CONSTRAINT ent_col_conv_role_chk CHECK ((visibilite = 'role') = (role_reserve IS NOT NULL)),
    CONSTRAINT ent_col_conv_nom_chk CHECK (nature <> 'salon' OR char_length(btrim(nom)) >= 1)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_col_conv_paire_uq
    ON ent_col_conv (etablissement_id, paire) WHERE paire IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS ent_col_conv_general_uq
    ON ent_col_conv (etablissement_id) WHERE general;
CREATE UNIQUE INDEX IF NOT EXISTS ent_col_conv_salon_nom_uq
    ON ent_col_conv (etablissement_id, lower(btrim(nom))) WHERE nature = 'salon' AND archive_le IS NULL;

CREATE TABLE IF NOT EXISTS ent_col_membre (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    conv_id UUID NOT NULL,
    user_id UUID NOT NULL REFERENCES ent_user (id) ON DELETE CASCADE,
    gerant BOOLEAN NOT NULL DEFAULT false,
    -- 'tout' : avisé de chaque nouveau message ; 'rien' : la conversation reste lisible, sans avis.
    avis TEXT NOT NULL DEFAULT 'tout' CHECK (avis IN ('tout', 'rien')),
    lu_le TIMESTAMPTZ NOT NULL DEFAULT '1970-01-01T00:00:00Z',
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    parti_le TIMESTAMPTZ,
    PRIMARY KEY (conv_id, user_id),
    CONSTRAINT ent_col_membre_conv_fk FOREIGN KEY (etablissement_id, conv_id)
        REFERENCES ent_col_conv (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_col_membre_user_idx ON ent_col_membre (etablissement_id, user_id)
    WHERE parti_le IS NULL;

CREATE TABLE IF NOT EXISTS ent_col_msg (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    conv_id UUID NOT NULL,
    auteur_user_id UUID NOT NULL REFERENCES ent_user (id),
    corps TEXT NOT NULL CHECK (char_length(corps) <= 8000),
    reponse_a UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ,
    retire_le TIMESTAMPTZ,
    retire_par UUID,
    CONSTRAINT ent_col_msg_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_col_msg_conv_fk FOREIGN KEY (etablissement_id, conv_id)
        REFERENCES ent_col_conv (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_col_msg_conv_idx ON ent_col_msg (etablissement_id, conv_id, cree_le DESC, id DESC);

-- Texte remplacé par une correction (trace ; ajout seul, effacée seulement par la purge de conservation).
CREATE TABLE IF NOT EXISTS ent_col_msg_version (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    message_id UUID NOT NULL,
    corps TEXT NOT NULL,
    remplace_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_col_msg_version_fk FOREIGN KEY (etablissement_id, message_id)
        REFERENCES ent_col_msg (etablissement_id, id)
);
CREATE OR REPLACE FUNCTION ent_col_version_garde() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF TG_OP = 'DELETE' AND current_setting('ent.col_purge', true) = 'on' THEN
        RETURN OLD;
    END IF;
    RAISE EXCEPTION 'ent_col_msg_version : ajout seul';
END
$$;
DROP TRIGGER IF EXISTS ent_col_msg_version_ajout_seul ON ent_col_msg_version;
CREATE TRIGGER ent_col_msg_version_ajout_seul BEFORE UPDATE OR DELETE ON ent_col_msg_version
    FOR EACH ROW EXECUTE FUNCTION ent_col_version_garde();

-- Pièces : même discipline que la messagerie des familles (quarantaine, antivirus, fichier servi normalisé).
CREATE TABLE IF NOT EXISTS ent_col_piece (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    message_id UUID NOT NULL,
    nom TEXT NOT NULL CHECK (char_length(nom) BETWEEN 1 AND 180),
    mime TEXT NOT NULL,
    taille INTEGER NOT NULL CHECK (taille >= 0),
    cle_original TEXT NOT NULL,
    sha256 TEXT NOT NULL,
    etat TEXT NOT NULL DEFAULT 'en_quarantaine'
        CHECK (etat IN ('en_quarantaine', 'saine', 'infectee', 'rejetee')),
    cle_servie TEXT,
    sha256_servi TEXT,
    mime_servi TEXT,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    analysee_le TIMESTAMPTZ,
    CONSTRAINT ent_col_piece_msg_fk FOREIGN KEY (etablissement_id, message_id)
        REFERENCES ent_col_msg (etablissement_id, id),
    CONSTRAINT ent_col_piece_saine_chk CHECK (etat <> 'saine' OR (cle_servie IS NOT NULL AND sha256_servi IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS ent_col_piece_msg_idx ON ent_col_piece (etablissement_id, message_id);
CREATE INDEX IF NOT EXISTS ent_col_piece_quarantaine_idx ON ent_col_piece (etablissement_id, cree_le)
    WHERE etat = 'en_quarantaine';

-- Conversations visibles d'un compte du personnel : membre présent, salon ouvert à tous, ou salon de son rôle.
-- Un rôle famille ou élève ne voit rien, quelles que soient les lignes présentes. La direction n'a aucun accès aux
-- conversations privées dont elle n'est pas membre (secret des correspondances, R-M46).
CREATE OR REPLACE FUNCTION ent_col_visibles(p_etab UUID, p_user UUID, p_role TEXT)
RETURNS TABLE (conv_id UUID)
LANGUAGE sql STABLE SET search_path = pg_catalog, public, pg_temp AS $$
    SELECT c.id FROM ent_col_conv c
     WHERE c.etablissement_id = p_etab AND c.archive_le IS NULL
       AND p_role NOT IN ('parent', 'eleve')
       AND (c.visibilite = 'tous'
            OR (c.visibilite = 'role' AND c.role_reserve = p_role)
            OR EXISTS (SELECT 1 FROM ent_col_membre m
                        WHERE m.etablissement_id = p_etab AND m.conv_id = c.id AND m.user_id = p_user
                          AND m.parti_le IS NULL))
$$;

DO $$
DECLARE
    t text;
BEGIN
    FOREACH t IN ARRAY ARRAY['ent_col_reglage', 'ent_col_conv', 'ent_col_membre', 'ent_col_msg',
                             'ent_col_msg_version', 'ent_col_piece'] LOOP
        EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', t);
        EXECUTE format('ALTER TABLE %I FORCE ROW LEVEL SECURITY', t);
        EXECUTE format('DROP POLICY IF EXISTS ent_rls_etablissement ON %I', t);
        EXECUTE format(
            'CREATE POLICY ent_rls_etablissement ON %I FOR ALL '
            'USING (etablissement_id = (SELECT ent_rls_etablissement()) '
            '  OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict()))) '
            'WITH CHECK (etablissement_id = (SELECT ent_rls_etablissement()) '
            '  OR ((SELECT ent_rls_etablissement()) IS NULL AND NOT (SELECT ent_rls_strict())))',
            t);
    END LOOP;
END
$$;

-- Notification navigateur (Web Push) : les deux clés publiques de l'abonnement ; `token` porte l'adresse.
ALTER TABLE ent_push_device ADD COLUMN IF NOT EXISTS web_p256dh TEXT;
ALTER TABLE ent_push_device ADD COLUMN IF NOT EXISTS web_auth TEXT;
