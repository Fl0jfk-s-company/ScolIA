-- Socle 6, lot P10 (PRS-120, PRS-125 ; R-P8, R-P16) : visites d'une journée et accès de secours. Additif.

-- ── Accès de consultation d'une visite (inspection, formateur, tuteur extérieur, contrôle) ──────────────────────────
-- Lecture seule, liste fermée, une journée prolongeable à cinq. Le droit tient à cette ligne, jamais au profil du compte.
CREATE TABLE IF NOT EXISTS ent_acces_temporaire (
    id                 UUID PRIMARY KEY,
    etablissement_id   UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    -- Fiche du visiteur : son compte peut être créé après l'ouverture (invitation).
    agent_id           UUID NOT NULL,
    nature             TEXT NOT NULL CHECK (nature IN ('inspection', 'formation', 'tutelle_externe', 'controle')),
    -- Enseignant visité, informé à l'ouverture.
    agent_concerne_id  UUID NOT NULL,
    lectures           TEXT[] NOT NULL
        CHECK (cardinality(lectures) BETWEEN 1 AND 4
               AND lectures <@ ARRAY['cahier', 'progression', 'edt', 'liste_classe']),
    jour_du            DATE NOT NULL,
    jour_au            DATE NOT NULL,
    ouvert_par_user_id UUID NOT NULL REFERENCES ent_user (id),
    revoque_le         TIMESTAMPTZ,
    revoque_par_user_id UUID REFERENCES ent_user (id),
    cree_le            TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_acces_temporaire_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_acces_temporaire_duree_chk CHECK (jour_au >= jour_du AND jour_au - jour_du <= 4),
    CONSTRAINT ent_acces_temporaire_revoque_chk CHECK ((revoque_le IS NULL) = (revoque_par_user_id IS NULL)),
    CONSTRAINT ent_acces_temporaire_pas_soi_chk CHECK (agent_id <> agent_concerne_id),
    CONSTRAINT ent_acces_temporaire_agent_fk FOREIGN KEY (etablissement_id, agent_id)
        REFERENCES ent_agent (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_acces_temporaire_concerne_fk FOREIGN KEY (etablissement_id, agent_concerne_id)
        REFERENCES ent_agent (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_acces_temporaire_agent_idx ON ent_acces_temporaire (etablissement_id, agent_id);

CREATE TABLE IF NOT EXISTS ent_acces_temporaire_cours (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    acces_id UUID NOT NULL,
    cours_id UUID NOT NULL,
    PRIMARY KEY (acces_id, cours_id),
    CONSTRAINT ent_acces_temporaire_cours_acces_fk FOREIGN KEY (etablissement_id, acces_id)
        REFERENCES ent_acces_temporaire (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_acces_temporaire_cours_cours_fk FOREIGN KEY (cours_id, etablissement_id)
        REFERENCES ent_cours (id, etablissement_id) ON DELETE RESTRICT
);

-- Chaque lecture est écrite avant d'être servie.
CREATE TABLE IF NOT EXISTS ent_acces_temporaire_lecture (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    acces_id UUID NOT NULL,
    lecture TEXT NOT NULL CHECK (lecture IN ('cahier', 'progression', 'edt', 'liste_classe')),
    cours_id UUID NOT NULL,
    lu_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_acces_temporaire_lecture_fk FOREIGN KEY (acces_id, cours_id)
        REFERENCES ent_acces_temporaire_cours (acces_id, cours_id) ON DELETE RESTRICT,
    CONSTRAINT ent_acces_temporaire_lecture_acces_fk FOREIGN KEY (etablissement_id, acces_id)
        REFERENCES ent_acces_temporaire (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_acces_temporaire_lecture_idx ON ent_acces_temporaire_lecture (etablissement_id, acces_id, lu_le DESC);

-- Seuls le dernier jour (jamais avancé : une fin anticipée est une révocation) et la révocation changent.
CREATE OR REPLACE FUNCTION ent_acces_temporaire_garde() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'ent_acces_temporaire : suppression interdite (révoquer)' USING ERRCODE = '23514';
    END IF;
    IF (NEW.id, NEW.etablissement_id, NEW.agent_id, NEW.nature, NEW.agent_concerne_id, NEW.lectures, NEW.jour_du,
        NEW.ouvert_par_user_id, NEW.cree_le)
       IS DISTINCT FROM
       (OLD.id, OLD.etablissement_id, OLD.agent_id, OLD.nature, OLD.agent_concerne_id, OLD.lectures, OLD.jour_du,
        OLD.ouvert_par_user_id, OLD.cree_le)
       OR NEW.jour_au < OLD.jour_au OR OLD.revoque_le IS NOT NULL THEN
        RAISE EXCEPTION 'ent_acces_temporaire : seules la prolongation et la révocation sont possibles' USING ERRCODE = '23514';
    END IF;
    RETURN NEW;
END
$$;
DROP TRIGGER IF EXISTS ent_acces_temporaire_garde_trg ON ent_acces_temporaire;
CREATE TRIGGER ent_acces_temporaire_garde_trg BEFORE UPDATE OR DELETE ON ent_acces_temporaire
    FOR EACH ROW EXECUTE FUNCTION ent_acces_temporaire_garde();
DROP TRIGGER IF EXISTS ent_acces_temporaire_cours_ajout_seul_trg ON ent_acces_temporaire_cours;
CREATE TRIGGER ent_acces_temporaire_cours_ajout_seul_trg BEFORE UPDATE OR DELETE ON ent_acces_temporaire_cours
    FOR EACH ROW EXECUTE FUNCTION rgp_g3b_ajout_seul();
DROP TRIGGER IF EXISTS ent_acces_temporaire_lecture_ajout_seul_trg ON ent_acces_temporaire_lecture;
CREATE TRIGGER ent_acces_temporaire_lecture_ajout_seul_trg BEFORE UPDATE OR DELETE ON ent_acces_temporaire_lecture
    FOR EACH ROW EXECUTE FUNCTION rgp_g3b_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_acces_temporaire', 'ent_acces_temporaire_cours', 'ent_acces_temporaire_lecture']);

-- ── Accès de secours (passkey perdue, récupération D-018 en cours) ──────────────────────────────────────────────────
-- Table de compte comme `ent_recuperation_passkey` : la fin de la récupération, faite hors de tout établissement, doit
-- pouvoir le clore. Un seul par récupération, 48 h au plus, valable dans l'établissement qui l'a ouvert seulement.
CREATE TABLE IF NOT EXISTS ent_acces_secours (
    id                 UUID PRIMARY KEY,
    recuperation_id    UUID NOT NULL UNIQUE REFERENCES ent_recuperation_passkey (id) ON DELETE CASCADE,
    user_id            UUID NOT NULL REFERENCES ent_user (id) ON DELETE CASCADE,
    etablissement_id   UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    code_hash          TEXT NOT NULL,
    ouvert_par_user_id UUID NOT NULL REFERENCES ent_user (id) ON DELETE CASCADE,
    created_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    expire_le          TIMESTAMPTZ NOT NULL,
    clos_le            TIMESTAMPTZ,
    CONSTRAINT ent_acces_secours_duree_chk CHECK (expire_le > created_at AND expire_le <= created_at + interval '48 hours')
);
CREATE INDEX IF NOT EXISTS ent_acces_secours_user_idx ON ent_acces_secours (user_id, etablissement_id);

-- Sessions ouvertes par un accès de secours : closes avec lui.
ALTER TABLE ent_session ADD COLUMN IF NOT EXISTS acces_secours_id UUID REFERENCES ent_acces_secours (id) ON DELETE SET NULL;
CREATE INDEX IF NOT EXISTS ent_session_acces_secours_idx ON ent_session (acces_secours_id) WHERE acces_secours_id IS NOT NULL;

-- Récupération terminée, annulée ou expirée : l'accès de secours et ses sessions se ferment aussitôt, quel que soit le
-- chemin (lien de la personne, connexion par passkey, fin du délai).
CREATE OR REPLACE FUNCTION ent_acces_secours_clore() RETURNS trigger
LANGUAGE plpgsql SET search_path = pg_catalog, public, pg_temp AS $$
BEGIN
    UPDATE ent_session SET revoked_at = now()
     WHERE revoked_at IS NULL
       AND acces_secours_id IN (SELECT s.id FROM ent_acces_secours s WHERE s.recuperation_id = NEW.id);
    UPDATE ent_acces_secours SET clos_le = now() WHERE recuperation_id = NEW.id AND clos_le IS NULL;
    RETURN NULL;
END
$$;
DROP TRIGGER IF EXISTS ent_acces_secours_clore_trg ON ent_recuperation_passkey;
CREATE TRIGGER ent_acces_secours_clore_trg AFTER UPDATE OF statut ON ent_recuperation_passkey
    FOR EACH ROW WHEN (OLD.statut = 'en_attente' AND NEW.statut <> 'en_attente')
    EXECUTE FUNCTION ent_acces_secours_clore();
