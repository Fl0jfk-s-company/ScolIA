-- 6471 — Rendez-vous d'inscription et portes ouvertes (socle 3, INS-20 à INS-24 ; reprise des modules de l'existant
-- sans agenda externe). Migration additive et rejouable.
--
-- * Les créneaux et réservations vivent dans ScolIA (§10.3) ; les invitations partent en iCal.
-- * Aucun envoi dans la transaction métier : les messages sont mis en file (`ent_accueil_public_envoi`), le corps
--   (qui porte un lien secret) est effacé une fois parti.
-- * Les liens de gestion sont des jetons de 256 bits dont seule l'empreinte est gardée.
-- * Un rendez-vous se rattache au dossier d'inscription existant (`dossier_id`) : jamais un second dossier.

CREATE TABLE IF NOT EXISTS ent_accueil_public_envoi (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    destinataire TEXT NOT NULL,
    sujet TEXT NOT NULL,
    corps TEXT NOT NULL,
    ics TEXT,
    statut TEXT NOT NULL DEFAULT 'a_envoyer' CHECK (statut IN ('a_envoyer', 'envoye', 'echec')),
    tentatives SMALLINT NOT NULL DEFAULT 0,
    prochain_essai TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    envoye_le TIMESTAMPTZ
);
CREATE INDEX IF NOT EXISTS ent_accueil_public_envoi_file_idx
    ON ent_accueil_public_envoi (prochain_essai) WHERE statut = 'a_envoyer';

CREATE TABLE IF NOT EXISTS ent_accueil_public_jeton (
    jeton_hash TEXT PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    objet TEXT NOT NULL CHECK (objet IN ('rdv', 'visite')),
    objet_id UUID NOT NULL,
    expire_le TIMESTAMPTZ NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS ent_accueil_public_jeton_objet_idx
    ON ent_accueil_public_jeton (etablissement_id, objet, objet_id);

-- Réglages par direction (école, collège, lycée…).
CREATE TABLE IF NOT EXISTS ent_rdv_insc_direction (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    code TEXT NOT NULL CHECK (code ~ '^[a-z0-9-]{2,40}$'),
    libelle TEXT NOT NULL CHECK (length(libelle) BETWEEN 1 AND 120),
    actif BOOLEAN NOT NULL DEFAULT TRUE,
    motif TEXT NOT NULL DEFAULT 'Rendez-vous d''inscription' CHECK (length(motif) <= 200),
    lieu TEXT NOT NULL DEFAULT '' CHECK (length(lieu) <= 300),
    adresse TEXT NOT NULL DEFAULT '' CHECK (length(adresse) <= 400),
    telephone TEXT NOT NULL DEFAULT '' CHECK (length(telephone) <= 40),
    texte_accueil TEXT NOT NULL DEFAULT '' CHECK (length(texte_accueil) <= 2000),
    destinataires TEXT[] NOT NULL DEFAULT '{}',
    horizon_jours INTEGER NOT NULL DEFAULT 90 CHECK (horizon_jours BETWEEN 1 AND 365),
    delai_min_heures INTEGER NOT NULL DEFAULT 24 CHECK (delai_min_heures BETWEEN 0 AND 720),
    annulation_min_heures INTEGER NOT NULL DEFAULT 48 CHECK (annulation_min_heures BETWEEN 0 AND 336),
    reconfirmation_jours INTEGER NOT NULL DEFAULT 7 CHECK (reconfirmation_jours BETWEEN 0 AND 30),
    dossier_obligatoire BOOLEAN NOT NULL DEFAULT TRUE,
    -- Durée de conservation des rendez-vous passés (purge quotidienne).
    conservation_mois INTEGER NOT NULL DEFAULT 12 CHECK (conservation_mois BETWEEN 1 AND 60),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (etablissement_id, code),
    UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS ent_rdv_insc_creneau (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    direction_id UUID NOT NULL,
    debut TIMESTAMPTZ NOT NULL,
    fin TIMESTAMPTZ NOT NULL CHECK (fin > debut),
    capacite INTEGER NOT NULL DEFAULT 1 CHECK (capacite BETWEEN 1 AND 50),
    hote TEXT NOT NULL DEFAULT '' CHECK (length(hote) <= 120),
    ferme BOOLEAN NOT NULL DEFAULT FALSE,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    FOREIGN KEY (etablissement_id, direction_id) REFERENCES ent_rdv_insc_direction (etablissement_id, id) ON DELETE CASCADE,
    UNIQUE (etablissement_id, direction_id, debut, hote),
    UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS ent_rdv_insc (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    direction_id UUID NOT NULL,
    creneau_id UUID,
    debut TIMESTAMPTZ NOT NULL,
    fin TIMESTAMPTZ NOT NULL,
    statut TEXT NOT NULL DEFAULT 'confirme'
        CHECK (statut IN ('confirme', 'a_replanifier', 'annule', 'honore', 'non_venu')),
    -- Annulation tardive de la famille : le créneau n'est pas remis en ligne.
    creneau_bloque BOOLEAN NOT NULL DEFAULT FALSE,
    email TEXT NOT NULL CHECK (length(email) BETWEEN 3 AND 254),
    responsable_nom TEXT NOT NULL DEFAULT '' CHECK (length(responsable_nom) <= 120),
    telephone TEXT NOT NULL DEFAULT '' CHECK (length(telephone) <= 40),
    eleve_prenom TEXT NOT NULL CHECK (length(eleve_prenom) BETWEEN 1 AND 80),
    eleve_nom TEXT NOT NULL CHECK (length(eleve_nom) BETWEEN 1 AND 80),
    eleve_naissance DATE,
    niveau TEXT NOT NULL DEFAULT '' CHECK (length(niveau) <= 40),
    regime TEXT NOT NULL DEFAULT '' CHECK (length(regime) <= 40),
    etablissement_origine TEXT NOT NULL DEFAULT '' CHECK (length(etablissement_origine) <= 200),
    dossier_id UUID,
    note_interne TEXT NOT NULL DEFAULT '' CHECK (length(note_interne) <= 2000),
    mot_famille TEXT NOT NULL DEFAULT '' CHECK (length(mot_famille) <= 1000),
    reconfirmation_demandee_le TIMESTAMPTZ,
    reconfirme_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    FOREIGN KEY (etablissement_id, direction_id) REFERENCES ent_rdv_insc_direction (etablissement_id, id),
    FOREIGN KEY (etablissement_id, creneau_id) REFERENCES ent_rdv_insc_creneau (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_rdv_insc_debut_idx ON ent_rdv_insc (etablissement_id, debut);
CREATE INDEX IF NOT EXISTS ent_rdv_insc_email_idx ON ent_rdv_insc (etablissement_id, email);
CREATE INDEX IF NOT EXISTS ent_rdv_insc_creneau_idx ON ent_rdv_insc (etablissement_id, creneau_id);

-- Portes ouvertes : une édition, ses créneaux par cycle, les visiteurs, l'équipe et les avis.
CREATE TABLE IF NOT EXISTS ent_po_edition (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    titre TEXT NOT NULL CHECK (length(titre) BETWEEN 1 AND 160),
    jour DATE NOT NULL,
    statut TEXT NOT NULL DEFAULT 'brouillon' CHECK (statut IN ('brouillon', 'ouverte', 'close', 'archivee')),
    adresse TEXT NOT NULL DEFAULT '' CHECK (length(adresse) <= 400),
    plan_url TEXT NOT NULL DEFAULT '' CHECK (length(plan_url) <= 500),
    telephone TEXT NOT NULL DEFAULT '' CHECK (length(telephone) <= 40),
    texte_accueil TEXT NOT NULL DEFAULT '' CHECK (length(texte_accueil) <= 2000),
    destinataires TEXT[] NOT NULL DEFAULT '{}',
    max_personnes INTEGER NOT NULL DEFAULT 4 CHECK (max_personnes BETWEEN 1 AND 20),
    -- Durée de conservation des visiteurs après le jour des portes ouvertes.
    conservation_mois INTEGER NOT NULL DEFAULT 12 CHECK (conservation_mois BETWEEN 1 AND 60),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS ent_po_creneau (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    edition_id UUID NOT NULL,
    cycle TEXT NOT NULL CHECK (length(cycle) BETWEEN 1 AND 60),
    debut TIME NOT NULL,
    duree_min INTEGER NOT NULL CHECK (duree_min BETWEEN 5 AND 480),
    places INTEGER NOT NULL CHECK (places BETWEEN 0 AND 500),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    FOREIGN KEY (etablissement_id, edition_id) REFERENCES ent_po_edition (etablissement_id, id) ON DELETE CASCADE,
    UNIQUE (etablissement_id, edition_id, cycle, debut),
    UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS ent_po_visite (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    edition_id UUID NOT NULL,
    creneau_id UUID NOT NULL,
    nom TEXT NOT NULL CHECK (length(nom) BETWEEN 1 AND 80),
    prenom TEXT NOT NULL DEFAULT '' CHECK (length(prenom) <= 80),
    email TEXT NOT NULL DEFAULT '' CHECK (length(email) <= 254),
    telephone TEXT NOT NULL DEFAULT '' CHECK (length(telephone) <= 40),
    nb_personnes INTEGER NOT NULL DEFAULT 1 CHECK (nb_personnes BETWEEN 1 AND 20),
    niveau_enfant TEXT NOT NULL DEFAULT '' CHECK (length(niveau_enfant) <= 40),
    origine TEXT NOT NULL DEFAULT 'web' CHECK (origine IN ('web', 'accueil')),
    statut TEXT NOT NULL DEFAULT 'inscrit' CHECK (statut IN ('inscrit', 'venu', 'annule')),
    venu_le TIMESTAMPTZ,
    avis_demande_le TIMESTAMPTZ,
    avis_note SMALLINT CHECK (avis_note BETWEEN 0 AND 10),
    avis_commentaire TEXT CHECK (length(avis_commentaire) <= 2000),
    avis_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    FOREIGN KEY (etablissement_id, edition_id) REFERENCES ent_po_edition (etablissement_id, id) ON DELETE CASCADE,
    FOREIGN KEY (etablissement_id, creneau_id) REFERENCES ent_po_creneau (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_po_visite_edition_idx ON ent_po_visite (etablissement_id, edition_id);
CREATE UNIQUE INDEX IF NOT EXISTS ent_po_visite_email_uq
    ON ent_po_visite (etablissement_id, edition_id, lower(email)) WHERE origine = 'web' AND statut <> 'annule';

CREATE TABLE IF NOT EXISTS ent_po_affectation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL,
    creneau_id UUID NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('ambassadeur', 'professeur', 'personnel')),
    nom TEXT NOT NULL CHECK (length(nom) BETWEEN 1 AND 120),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    FOREIGN KEY (etablissement_id, creneau_id) REFERENCES ent_po_creneau (etablissement_id, id) ON DELETE CASCADE,
    UNIQUE (etablissement_id, creneau_id, role, nom)
);

SELECT ent_rls_poser(ARRAY[
    'ent_accueil_public_envoi',
    'ent_accueil_public_jeton',
    'ent_rdv_insc_direction',
    'ent_rdv_insc_creneau',
    'ent_rdv_insc',
    'ent_po_edition',
    'ent_po_creneau',
    'ent_po_visite',
    'ent_po_affectation'
]);

-- Fuseau de l'établissement (même règle que ent_aujourdhui_etab) : jours et heures saisis ↔ instants.
CREATE OR REPLACE FUNCTION ent_accueil_fuseau(etab UUID) RETURNS TEXT
LANGUAGE sql STABLE SET search_path = pg_catalog, public, pg_temp
AS $$
    SELECT COALESCE((SELECT p.fuseau FROM ent_etablissement_parametre p WHERE p.etablissement_id = etab), 'Europe/Paris')
$$;
