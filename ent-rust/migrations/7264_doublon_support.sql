-- Socle 28, lots MS7 et MS8 : année de doublon (dépôts de l'outil officiel, écarts) ; support de l'éditeur (demandes, autorisations
-- bornées, traces). Additif et rejouable. Aucun fichier déposé n'est gardé : seuls les écarts et les mesures le sont.

-- R-MSE9 : un seul outil prévient les familles. En doublon ou en suivi, c'est l'outil officiel tant que la direction n'a pas coché ici.
ALTER TABLE mes_module ADD COLUMN IF NOT EXISTS avise_familles BOOLEAN NOT NULL DEFAULT false;

CREATE TABLE IF NOT EXISTS rep_doublon_depot (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    domaine TEXT NOT NULL CHECK (domaine IN ('effectifs', 'absences', 'moyennes')),
    periode_debut DATE NOT NULL,
    periode_fin DATE NOT NULL,
    -- Lundi de la semaine du dépôt : le tableau garde le dernier dépôt de chaque semaine.
    semaine DATE NOT NULL,
    elements INTEGER NOT NULL CHECK (elements >= 0),
    concordants INTEGER NOT NULL CHECK (concordants BETWEEN 0 AND elements),
    depose_par UUID NOT NULL REFERENCES ent_user (id),
    depose_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT rep_doublon_depot_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT rep_doublon_depot_periode_chk CHECK (periode_fin >= periode_debut)
);
CREATE INDEX IF NOT EXISTS rep_doublon_depot_idx ON rep_doublon_depot (etablissement_id, domaine, depose_le DESC);

CREATE TABLE IF NOT EXISTS rep_doublon_ecart (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    depot_id UUID NOT NULL,
    eleve_id UUID,
    classe_id UUID,
    -- Ligne du fichier sans correspondance dans ScolIA : ce que le fichier disait.
    libelle_officiel TEXT CHECK (libelle_officiel IS NULL OR char_length(btrim(libelle_officiel)) BETWEEN 1 AND 160),
    indicateur TEXT NOT NULL CHECK (indicateur IN ('effectif', 'demi_journees', 'non_justifiees', 'moyenne', 'inconnu')),
    valeur_scolia TEXT CHECK (valeur_scolia IS NULL OR length(valeur_scolia) <= 40),
    valeur_officiel TEXT CHECK (valeur_officiel IS NULL OR length(valeur_officiel) <= 40),
    nature TEXT NOT NULL CHECK (nature IN ('scolia_plus', 'officiel_plus', 'differentes', 'absent_scolia', 'absent_officiel')),
    etat TEXT NOT NULL DEFAULT 'ouvert' CHECK (etat IN ('ouvert', 'explique', 'signale')),
    explication TEXT CHECK (explication IS NULL OR char_length(btrim(explication)) BETWEEN 3 AND 500),
    traite_par UUID REFERENCES ent_user (id),
    traite_le TIMESTAMPTZ,
    CONSTRAINT rep_doublon_ecart_depot_fk FOREIGN KEY (etablissement_id, depot_id)
        REFERENCES rep_doublon_depot (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT rep_doublon_ecart_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES ent_eleve (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT rep_doublon_ecart_traite_chk CHECK ((etat = 'ouvert') = (traite_le IS NULL)),
    CONSTRAINT rep_doublon_ecart_explique_chk CHECK (etat <> 'explique' OR explication IS NOT NULL)
);
CREATE INDEX IF NOT EXISTS rep_doublon_ecart_depot_idx ON rep_doublon_ecart (etablissement_id, depot_id, etat);
CREATE INDEX IF NOT EXISTS rep_doublon_ecart_eleve_idx ON rep_doublon_ecart (etablissement_id, eleve_id) WHERE eleve_id IS NOT NULL;

-- Les personnes de l'éditeur sont dans `plt_operateur` (lot MS1b : compte nominatif, engagement de confidentialité signé). Le nom
-- montré aux établissements est posé par la console ; sans lui, aucune demande d'accès ne part.
ALTER TABLE plt_operateur ADD COLUMN IF NOT EXISTS nom TEXT CHECK (nom IS NULL OR char_length(btrim(nom)) BETWEEN 2 AND 120);

CREATE TABLE IF NOT EXISTS sup_demande (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    numero INTEGER NOT NULL CHECK (numero >= 1),
    ouverte_par UUID NOT NULL REFERENCES ent_user (id),
    categorie TEXT NOT NULL CHECK (categorie IN ('panne', 'usage', 'donnees', 'compte', 'facture', 'autre')),
    gravite TEXT NOT NULL CHECK (gravite IN ('bloquant', 'genant', 'question')),
    objet TEXT NOT NULL CHECK (char_length(btrim(objet)) BETWEEN 5 AND 160),
    -- Contexte technique seulement : écran sans identifiant, version de l'application.
    ecran_code TEXT NOT NULL DEFAULT '' CHECK (length(ecran_code) <= 120),
    version TEXT NOT NULL DEFAULT '' CHECK (length(version) <= 40),
    etat TEXT NOT NULL DEFAULT 'ouverte' CHECK (etat IN ('ouverte', 'prise', 'attente', 'resolue', 'close')),
    prise_par UUID REFERENCES plt_operateur (user_id),
    -- Réponse attendue au plus tard (S-566), en heures ouvrées.
    echeance_le TIMESTAMPTZ NOT NULL,
    resolue_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT sup_demande_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT sup_demande_numero_uq UNIQUE (etablissement_id, numero)
);
CREATE INDEX IF NOT EXISTS sup_demande_etat_idx ON sup_demande (etablissement_id, etat, cree_le DESC);

CREATE TABLE IF NOT EXISTS sup_message (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    demande_id UUID NOT NULL,
    auteur_user_id UUID REFERENCES ent_user (id),
    operateur_id UUID REFERENCES plt_operateur (user_id),
    texte TEXT NOT NULL CHECK (char_length(btrim(texte)) BETWEEN 1 AND 4000),
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT sup_message_demande_fk FOREIGN KEY (etablissement_id, demande_id)
        REFERENCES sup_demande (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT sup_message_auteur_chk CHECK ((auteur_user_id IS NULL) <> (operateur_id IS NULL))
);
CREATE INDEX IF NOT EXISTS sup_message_demande_idx ON sup_message (etablissement_id, demande_id, le);

-- Accès de l'éditeur aux données : jamais par défaut, toujours en lecture, demandé, accordé, borné, révocable (R-MSE16).
CREATE TABLE IF NOT EXISTS sup_autorisation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    demande_id UUID NOT NULL,
    operateur_id UUID NOT NULL REFERENCES plt_operateur (user_id),
    motif TEXT NOT NULL CHECK (char_length(btrim(motif)) BETWEEN 5 AND 500),
    -- S-567 : quatre heures au plus.
    duree_minutes SMALLINT NOT NULL CHECK (duree_minutes BETWEEN 15 AND 240),
    -- Vrai : les noms apparaissent. Faux : identités remplacées.
    noms_visibles BOOLEAN NOT NULL DEFAULT false,
    -- Limite à une classe ou à un élève, facultative.
    eleve_id UUID,
    classe_id UUID,
    etat TEXT NOT NULL DEFAULT 'demandee' CHECK (etat IN ('demandee', 'accordee', 'refusee', 'revoquee')),
    demandee_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    decidee_par UUID REFERENCES ent_user (id),
    decidee_le TIMESTAMPTZ,
    fin_le TIMESTAMPTZ,
    revoquee_par UUID REFERENCES ent_user (id),
    revoquee_le TIMESTAMPTZ,
    CONSTRAINT sup_autorisation_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT sup_autorisation_demande_fk FOREIGN KEY (etablissement_id, demande_id)
        REFERENCES sup_demande (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT sup_autorisation_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES ent_eleve (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT sup_autorisation_sujet_chk CHECK (eleve_id IS NULL OR classe_id IS NULL),
    CONSTRAINT sup_autorisation_decidee_chk CHECK ((etat = 'demandee') = (decidee_le IS NULL)),
    CONSTRAINT sup_autorisation_fin_chk CHECK ((etat IN ('accordee', 'revoquee')) = (fin_le IS NOT NULL)),
    CONSTRAINT sup_autorisation_duree_chk CHECK (fin_le IS NULL OR fin_le <= decidee_le + interval '4 hours'),
    CONSTRAINT sup_autorisation_revoquee_chk CHECK ((etat = 'revoquee') = (revoquee_le IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS sup_autorisation_etat_idx ON sup_autorisation (etablissement_id, etat, demandee_le DESC);
CREATE INDEX IF NOT EXISTS sup_autorisation_eleve_idx ON sup_autorisation (etablissement_id, eleve_id) WHERE eleve_id IS NOT NULL;

-- La santé et le suivi psychologique et social ne figurent pas dans la liste : la base elle-même les refuse.
CREATE TABLE IF NOT EXISTS sup_autorisation_domaine (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    autorisation_id UUID NOT NULL,
    domaine TEXT NOT NULL CHECK (domaine IN ('comptes', 'structure', 'absences', 'notes', 'facturation')),
    PRIMARY KEY (etablissement_id, autorisation_id, domaine),
    CONSTRAINT sup_autorisation_domaine_fk FOREIGN KEY (etablissement_id, autorisation_id)
        REFERENCES sup_autorisation (etablissement_id, id) ON DELETE CASCADE
);

-- Ce que l'éditeur a ouvert pendant une autorisation : c'est le rapport de fin d'intervention.
CREATE TABLE IF NOT EXISTS sup_consultation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    autorisation_id UUID NOT NULL,
    domaine TEXT NOT NULL CHECK (domaine IN ('comptes', 'structure', 'absences', 'notes', 'facturation')),
    lignes INTEGER NOT NULL CHECK (lignes >= 0),
    noms_visibles BOOLEAN NOT NULL,
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT sup_consultation_autorisation_fk FOREIGN KEY (etablissement_id, autorisation_id)
        REFERENCES sup_autorisation (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS sup_consultation_idx ON sup_consultation (etablissement_id, autorisation_id, le);

-- Accès technique d'urgence (R-MSE17) : files et compteurs seulement, jamais une donnée de personne ; signalé à la direction.
CREATE TABLE IF NOT EXISTS sup_urgence (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    operateur_id UUID NOT NULL REFERENCES plt_operateur (user_id),
    motif TEXT NOT NULL CHECK (char_length(btrim(motif)) BETWEEN 5 AND 500),
    le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS sup_urgence_idx ON sup_urgence (etablissement_id, le DESC);

SELECT ent_rls_poser(ARRAY['rep_doublon_depot', 'rep_doublon_ecart', 'sup_demande', 'sup_message', 'sup_autorisation',
    'sup_autorisation_domaine', 'sup_consultation', 'sup_urgence']);
