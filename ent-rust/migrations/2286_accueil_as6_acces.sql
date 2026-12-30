-- Socle 14, AS6 : personnes à qui l'accès est refusé, accès temporaires des prestataires, posture de vigilance.

CREATE TABLE IF NOT EXISTS ent_accueil_acces_refuse (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    nom              TEXT NOT NULL CHECK (char_length(btrim(nom)) BETWEEN 1 AND 100),
    prenom           TEXT NOT NULL CHECK (char_length(btrim(prenom)) BETWEEN 1 AND 100),
    consigne         TEXT NOT NULL CHECK (char_length(btrim(consigne)) BETWEEN 1 AND 300),
    -- Motif visible de la seule direction.
    motif            TEXT NOT NULL CHECK (char_length(btrim(motif)) BETWEEN 1 AND 1000),
    fin              DATE,
    pose_par         UUID NOT NULL REFERENCES ent_user (id),
    pose_le          TIMESTAMPTZ NOT NULL,
    leve_par         UUID REFERENCES ent_user (id),
    leve_le          TIMESTAMPTZ,
    leve_motif       TEXT CHECK (leve_motif IS NULL OR char_length(btrim(leve_motif)) BETWEEN 1 AND 300),
    CHECK ((leve_le IS NULL) = (leve_par IS NULL))
);
CREATE INDEX IF NOT EXISTS ent_accueil_acces_refuse_idx ON ent_accueil_acces_refuse (etablissement_id) WHERE leve_le IS NULL;

CREATE TABLE IF NOT EXISTS ent_accueil_acces_temporaire (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    organisme        TEXT NOT NULL CHECK (char_length(btrim(organisme)) BETWEEN 1 AND 120),
    referent         TEXT NOT NULL CHECK (char_length(btrim(referent)) BETWEEN 1 AND 80),
    debut            DATE NOT NULL,
    fin              DATE NOT NULL,
    -- Un intervenant nommé par ligne, « Nom Prénom ».
    intervenants     TEXT NOT NULL CHECK (char_length(intervenants) BETWEEN 1 AND 2000),
    cree_par         UUID NOT NULL REFERENCES ent_user (id),
    cree_le          TIMESTAMPTZ NOT NULL,
    clos_le          TIMESTAMPTZ,
    CHECK (fin >= debut AND fin - debut <= 366)
);
CREATE INDEX IF NOT EXISTS ent_accueil_acces_temporaire_idx ON ent_accueil_acces_temporaire (etablissement_id, fin);

CREATE TABLE IF NOT EXISTS ent_accueil_posture (
    id               UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    niveau           TEXT NOT NULL CHECK (niveau IN ('vigilance', 'securite_renforcee', 'urgence_attentat')),
    consignes        TEXT NOT NULL CHECK (char_length(consignes) <= 1000),
    posee_par        UUID NOT NULL REFERENCES ent_user (id),
    posee_le         TIMESTAMPTZ NOT NULL
);
CREATE INDEX IF NOT EXISTS ent_accueil_posture_idx ON ent_accueil_posture (etablissement_id, posee_le DESC);

DROP TRIGGER IF EXISTS ent_accueil_posture_ajout_seul ON ent_accueil_posture;
CREATE TRIGGER ent_accueil_posture_ajout_seul BEFORE UPDATE OR DELETE ON ent_accueil_posture
    FOR EACH ROW EXECUTE FUNCTION public.ent_accueil_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_accueil_acces_refuse', 'ent_accueil_acces_temporaire', 'ent_accueil_posture']);
