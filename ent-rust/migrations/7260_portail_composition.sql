-- Socle 29, lots P10, P12 et P13 (POR-216 à POR-225, POR-242, POR-256 ; R-PO15) : composition de l'accueil,
-- liens de l'établissement, postes partagés, signalements et mesure d'audience sans personne. Additif et rejouable.
-- Aucune de ces tables n'ouvre un droit : une tuile rangée en tête reste absente si le droit manque.

-- ── Ce que la personne choisit ──────────────────────────────────────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS ent_portail_reglage (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    compte_id UUID NOT NULL REFERENCES ent_user (id) ON DELETE CASCADE,
    -- Vide : le défaut du profil (activé pour l'accueil, désactivé ailleurs).
    mode_discret BOOLEAN,
    langue TEXT NOT NULL DEFAULT 'fr' CHECK (langue IN ('fr', 'en', 'ar', 'es', 'pt', 'tr', 'uk')),
    -- L'assistant ne lit ni l'accueil ni l'à-faire de la personne (POR-251).
    ia_exclue BOOLEAN NOT NULL DEFAULT false,
    -- La personne ne veut pas être comptée, même sans être reconnue.
    mesure_refusee BOOLEAN NOT NULL DEFAULT false,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, compte_id)
);

CREATE TABLE IF NOT EXISTS ent_portail_disposition (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    compte_id UUID NOT NULL REFERENCES ent_user (id) ON DELETE CASCADE,
    -- Une disposition par casquette : l'espace parent d'un professeur ne suit pas son espace de travail.
    profil_code TEXT NOT NULL CHECK (profil_code ~ '^[a-z_]{3,30}$'),
    tuile_code TEXT NOT NULL CHECK (tuile_code ~ '^[a-z0-9_]+(\.[a-z0-9_]+)+$' AND length(tuile_code) <= 80),
    rang SMALLINT NOT NULL CHECK (rang BETWEEN 0 AND 99),
    epinglee BOOLEAN NOT NULL DEFAULT false,
    masquee BOOLEAN NOT NULL DEFAULT false,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, compte_id, profil_code, tuile_code),
    CONSTRAINT ent_portail_disposition_essentielle_chk
        CHECK (NOT masquee OR tuile_code NOT IN ('afaire.famille', 'journee.modifiee')),
    CONSTRAINT ent_portail_disposition_coherence_chk CHECK (NOT (epinglee AND masquee))
);

-- ── Ce que l'établissement choisit ──────────────────────────────────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS ent_portail_modele (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    profil_code TEXT NOT NULL CHECK (profil_code ~ '^[a-z_]{3,30}$'),
    tuile_code TEXT NOT NULL CHECK (tuile_code ~ '^[a-z0-9_]+(\.[a-z0-9_]+)+$' AND length(tuile_code) <= 80),
    rang SMALLINT NOT NULL CHECK (rang BETWEEN 0 AND 99),
    modifie_par UUID NOT NULL REFERENCES ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, profil_code, tuile_code)
);

CREATE TABLE IF NOT EXISTS ent_portail_raccourci (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    profil_code TEXT NOT NULL CHECK (profil_code ~ '^[a-z_]{3,30}$'),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 60),
    -- Écran de l'application seulement : l'écran visé applique ses propres droits.
    chemin TEXT NOT NULL CHECK (chemin ~ '^/web(/[a-z0-9-]+)+$' AND length(chemin) <= 120),
    rang SMALLINT NOT NULL CHECK (rang BETWEEN 0 AND 99),
    modifie_par UUID NOT NULL REFERENCES ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_portail_raccourci_uq UNIQUE (etablissement_id, profil_code, chemin)
);

CREATE TABLE IF NOT EXISTS ent_portail_lien (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 60),
    url TEXT NOT NULL CHECK (url ~ '^https://[^[:space:]@]+$' AND length(url) <= 500),
    rang SMALLINT NOT NULL CHECK (rang BETWEEN 0 AND 99),
    modifie_par UUID NOT NULL REFERENCES ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_portail_lien_etab_id_uq UNIQUE (etablissement_id, id)
);
-- Aucune ligne pour un lien : il est montré à tous.
CREATE TABLE IF NOT EXISTS ent_portail_lien_public (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    lien_id UUID NOT NULL,
    profil_code TEXT NOT NULL CHECK (profil_code ~ '^[a-z_]{3,30}$'),
    PRIMARY KEY (etablissement_id, lien_id, profil_code),
    CONSTRAINT ent_portail_lien_public_lien_fk FOREIGN KEY (etablissement_id, lien_id)
        REFERENCES ent_portail_lien (etablissement_id, id) ON DELETE CASCADE
);

-- Poste partagé (accueil, tableau d'une salle) : écran discret d'office et session fermée après une inactivité courte.
CREATE TABLE IF NOT EXISTS ent_portail_poste_partage (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 60),
    -- Empreinte du jeton déposé sur le poste ; le jeton lui-même n'est jamais gardé.
    jeton_empreinte TEXT NOT NULL CHECK (jeton_empreinte ~ '^[0-9a-f]{64}$'),
    inactivite_minutes SMALLINT NOT NULL DEFAULT 10 CHECK (inactivite_minutes BETWEEN 2 AND 60),
    cree_par UUID NOT NULL REFERENCES ent_user (id),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_le TIMESTAMPTZ,
    CONSTRAINT ent_portail_poste_partage_jeton_uq UNIQUE (etablissement_id, jeton_empreinte)
);

-- Journal des réglages de l'établissement (modèles, liens, postes) : qui a changé quoi, en clair.
CREATE TABLE IF NOT EXISTS ent_portail_journal (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    objet TEXT NOT NULL CHECK (objet IN ('modele', 'liens', 'poste', 'mesure')),
    resume TEXT NOT NULL CHECK (char_length(resume) BETWEEN 1 AND 300),
    par UUID NOT NULL REFERENCES ent_user (id),
    le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS ent_portail_journal_le_idx ON ent_portail_journal (etablissement_id, le DESC);

-- ── Signaler un problème, une idée ou un défaut d'accessibilité ─────────────────────────────────────────────────────
CREATE TABLE IF NOT EXISTS mes_retour (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    auteur_user_id UUID NOT NULL REFERENCES ent_user (id) ON DELETE CASCADE,
    nature TEXT NOT NULL CHECK (nature IN ('probleme', 'idee', 'accessibilite', 'ecart_doublon')),
    -- Écran d'où part le signalement, sans identifiant (jamais l'adresse complète).
    ecran_code TEXT NOT NULL DEFAULT '' CHECK (length(ecran_code) <= 120),
    version TEXT NOT NULL DEFAULT '' CHECK (length(version) <= 40),
    texte TEXT NOT NULL CHECK (char_length(btrim(texte)) BETWEEN 5 AND 2000),
    etat TEXT NOT NULL DEFAULT 'recu' CHECK (etat IN ('recu', 'en_cours', 'resolu', 'ecarte')),
    reponse TEXT CHECK (reponse IS NULL OR char_length(btrim(reponse)) BETWEEN 1 AND 1000),
    traite_par UUID REFERENCES ent_user (id),
    traite_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT mes_retour_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT mes_retour_traite_chk CHECK ((traite_le IS NULL) = (etat = 'recu'))
);
CREATE INDEX IF NOT EXISTS mes_retour_etat_idx ON mes_retour (etablissement_id, etat, cree_le DESC);
CREATE INDEX IF NOT EXISTS mes_retour_auteur_idx ON mes_retour (etablissement_id, auteur_user_id);

-- ── Mesure d'audience : des nombres par jour, aucun compte, aucun appareil, aucune adresse ──────────────────────────
CREATE TABLE IF NOT EXISTS ent_portail_audience (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    jour DATE NOT NULL,
    profil_code TEXT NOT NULL CHECK (profil_code ~ '^[a-z_]{3,30}$'),
    support TEXT NOT NULL CHECK (support IN ('web', 'mobile')),
    ecran_code TEXT NOT NULL CHECK (ecran_code ~ '^[a-z][a-z0-9-]*(/[a-z][a-z0-9-]*)*$' AND length(ecran_code) <= 80),
    nombre INTEGER NOT NULL DEFAULT 1 CHECK (nombre > 0),
    PRIMARY KEY (etablissement_id, jour, profil_code, support, ecran_code)
);
CREATE TABLE IF NOT EXISTS ent_portail_reglage_etab (
    etablissement_id UUID PRIMARY KEY
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    mesure_active BOOLEAN NOT NULL DEFAULT true,
    -- Vrai : les familles et les élèves voient la consigne officielle dès qu'une alerte réelle est ouverte.
    alerte_familles BOOLEAN NOT NULL DEFAULT true,
    modifie_par UUID NOT NULL REFERENCES ent_user (id),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

SELECT ent_rls_poser(ARRAY[
    'ent_portail_reglage', 'ent_portail_disposition', 'ent_portail_modele', 'ent_portail_raccourci',
    'ent_portail_lien', 'ent_portail_lien_public', 'ent_portail_poste_partage', 'ent_portail_journal',
    'mes_retour', 'ent_portail_audience', 'ent_portail_reglage_etab'
]);
