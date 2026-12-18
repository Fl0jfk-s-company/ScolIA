-- 2384 — Socle 19, lot AG4 : rendez-vous individuels (famille, élève, personnel).
-- Réf. : 19_AGENDA_RDV.md §10, §19.3 (AGD-150 à AGD-183), §25, R-AG3, R-AG4, R-AG7, R-AG9, R-AG12, R-AG13,
-- R-AG17, R-AG22 ; pièges §21.4 (1, 4, 5, 7).
--
-- * Un rendez-vous naît « demandé » (famille, élève majeur) ou « proposé » (personnel : 1 à 5 créneaux), devient
--   « confirmé » quand un participant choisit un créneau, puis « honoré » ou « non venu ». « annulé », « refusé »
--   et « à revoir » sont terminaux ou suspendus. L'heure n'est portée par la ligne que confirmée.
-- * Deux rendez-vous confirmés du même hôte ne se chevauchent jamais (EXCLUDE USING gist), quel que soit le
--   chemin d'écriture (R-AG4 : un conflit lisible, jamais une erreur 500).
-- * Le fil des faits est en AJOUT SEUL (`ent_agenda_ajout_seul`, migration 2380) : une annulation ne supprime ni
--   n'efface rien (R-AG3, piège 5).
-- * `restreint` est DÉRIVÉ de la nature (colonne générée), jamais saisi (R-AG7). Le motif détaillé et la suite
--   sont chiffrés par `champs_chiffres` ; aucune colonne JSON (D-036).
-- * Rejouable.

CREATE TABLE IF NOT EXISTS ent_agenda_rdv (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    -- Élève objet du rendez-vous ; NULL seulement après effacement de l'élève (le rendez-vous reste au fil).
    eleve_id UUID,
    nature TEXT NOT NULL DEFAULT 'scolaire' CHECK (nature IN (
        'scolaire', 'vie_scolaire', 'direction', 'orientation', 'convocation',
        'psychologue', 'infirmerie', 'social', 'disciplinaire', 'protection')),
    restreint BOOLEAN GENERATED ALWAYS AS (
        nature IN ('psychologue', 'infirmerie', 'social', 'disciplinaire', 'protection')) STORED,
    hote_user_id UUID NOT NULL,
    initiative TEXT NOT NULL CHECK (initiative IN ('personnel', 'famille', 'eleve')),
    demande_par_user_id UUID NOT NULL,
    motif_categorie TEXT NOT NULL DEFAULT 'autre' CHECK (motif_categorie IN (
        'resultats', 'comportement', 'assiduite', 'orientation', 'organisation', 'sante_logistique', 'autre')),
    -- Texte libre, chiffré (`enc:v1:…`) : donc plus long que le texte clair (200 caractères au plus).
    motif_detail TEXT CHECK (motif_detail IS NULL OR length(motif_detail) <= 1500),
    modalite TEXT NOT NULL DEFAULT 'sur_place' CHECK (modalite IN ('sur_place', 'telephone', 'visio')),
    salle_id UUID,
    lieu_texte TEXT CHECK (lieu_texte IS NULL OR length(lieu_texte) <= 200),
    accessibilite BOOLEAN NOT NULL DEFAULT false,
    interprete BOOLEAN NOT NULL DEFAULT false,
    obligatoire BOOLEAN NOT NULL DEFAULT false,
    statut TEXT NOT NULL DEFAULT 'demande' CHECK (statut IN (
        'demande', 'propose', 'confirme', 'honore', 'non_venu', 'annule', 'refuse', 'a_revoir')),
    debut TIMESTAMPTZ,
    fin TIMESTAMPTZ,
    -- Dernier créneau libéré par un report (pour le fil et les avis).
    report_de_debut TIMESTAMPTZ,
    empeche_le TIMESTAMPTZ,
    version INTEGER NOT NULL DEFAULT 1 CHECK (version > 0),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_agenda_rdv_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_agenda_rdv_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES ent_eleve (etablissement_id, id) ON DELETE SET NULL (eleve_id),
    CONSTRAINT ent_agenda_rdv_salle_fk FOREIGN KEY (etablissement_id, salle_id)
        REFERENCES ent_salle (etablissement_id, id),
    CONSTRAINT ent_agenda_rdv_plage_chk CHECK (
        (debut IS NULL AND fin IS NULL) OR (debut IS NOT NULL AND fin > debut AND fin <= debut + interval '4 hours')),
    CONSTRAINT ent_agenda_rdv_heure_chk CHECK (
        statut NOT IN ('confirme', 'honore', 'non_venu') OR debut IS NOT NULL),
    -- Un rendez-vous restreint est sur place ou par téléphone depuis un lieu de l'hôte : jamais de lien
    -- de visio libre (la logistique seule vit au 19, le contenu chez le propriétaire).
    CONSTRAINT ent_agenda_rdv_pas_de_chevauchement EXCLUDE USING gist (
        etablissement_id WITH =, hote_user_id WITH =, tstzrange(debut, fin) WITH &&)
        WHERE (statut IN ('confirme', 'honore', 'non_venu') AND debut IS NOT NULL)
);
CREATE INDEX IF NOT EXISTS ent_agenda_rdv_hote_idx
    ON ent_agenda_rdv (etablissement_id, hote_user_id, statut, debut);
CREATE INDEX IF NOT EXISTS ent_agenda_rdv_eleve_idx
    ON ent_agenda_rdv (etablissement_id, eleve_id, created_at);

-- Participants : responsables, élève, collègue invité. L'hôte est porté par `ent_agenda_rdv.hote_user_id`.
-- `informe_seulement` : autre parent d'un foyer distinct, informé de l'existence sans heure ni lieu (R-AG12).
CREATE TABLE IF NOT EXISTS ent_agenda_rdv_participant (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    rdv_id UUID NOT NULL,
    user_id UUID NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('responsable', 'eleve', 'collegue')),
    informe_seulement BOOLEAN NOT NULL DEFAULT false,
    presence TEXT CHECK (presence IS NULL OR presence IN ('present', 'absent')),
    ajoute_par_user_id UUID,
    ajoute_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    retire_le TIMESTAMPTZ,
    CONSTRAINT ent_agenda_rdv_participant_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_agenda_rdv_participant_rdv_fk FOREIGN KEY (etablissement_id, rdv_id)
        REFERENCES ent_agenda_rdv (etablissement_id, id) ON DELETE RESTRICT
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_agenda_rdv_participant_actif_uq
    ON ent_agenda_rdv_participant (etablissement_id, rdv_id, user_id) WHERE retire_le IS NULL;
CREATE INDEX IF NOT EXISTS ent_agenda_rdv_participant_user_idx
    ON ent_agenda_rdv_participant (etablissement_id, user_id) WHERE retire_le IS NULL;

-- Créneaux proposés (1 à 5). Un seul est choisi ; les autres restent au fil.
CREATE TABLE IF NOT EXISTS ent_agenda_rdv_proposition (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    rdv_id UUID NOT NULL,
    -- Série de propositions (une nouvelle série à chaque proposition ou report).
    serie INTEGER NOT NULL DEFAULT 1 CHECK (serie > 0),
    rang SMALLINT NOT NULL CHECK (rang BETWEEN 1 AND 5),
    debut TIMESTAMPTZ NOT NULL,
    fin TIMESTAMPTZ NOT NULL,
    choisie BOOLEAN NOT NULL DEFAULT false,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_agenda_rdv_proposition_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_agenda_rdv_proposition_rdv_fk FOREIGN KEY (etablissement_id, rdv_id)
        REFERENCES ent_agenda_rdv (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_agenda_rdv_proposition_plage_chk CHECK (fin > debut AND fin <= debut + interval '4 hours'),
    CONSTRAINT ent_agenda_rdv_proposition_rang_uq UNIQUE (etablissement_id, rdv_id, serie, rang)
);

-- Fil des faits : AJOUT SEUL (R-AG3). `motif_public` est montré aux participants.
CREATE TABLE IF NOT EXISTS ent_agenda_rdv_fait (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    rdv_id UUID NOT NULL,
    fait TEXT NOT NULL CHECK (fait IN (
        'demande', 'propose', 'refuse', 'confirme', 'reporte', 'annule_participant', 'annule_hote',
        'empechement', 'honore', 'non_venu', 'a_revoir', 'participant_ajoute', 'participant_retire',
        'modalite', 'rappel')),
    par_user_id UUID,
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    motif_public TEXT CHECK (motif_public IS NULL OR length(motif_public) <= 300),
    CONSTRAINT ent_agenda_rdv_fait_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_agenda_rdv_fait_rdv_fk FOREIGN KEY (etablissement_id, rdv_id)
        REFERENCES ent_agenda_rdv (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_agenda_rdv_fait_motif_chk CHECK (
        fait NOT IN ('annule_hote', 'refuse', 'a_revoir') OR length(btrim(coalesce(motif_public, ''))) > 0)
);
CREATE INDEX IF NOT EXISTS ent_agenda_rdv_fait_idx
    ON ent_agenda_rdv_fait (etablissement_id, rdv_id, le);
DROP TRIGGER IF EXISTS ent_agenda_rdv_fait_immuable ON ent_agenda_rdv_fait;
CREATE TRIGGER ent_agenda_rdv_fait_immuable
    BEFORE UPDATE OR DELETE ON ent_agenda_rdv_fait
    FOR EACH ROW EXECUTE FUNCTION ent_agenda_ajout_seul();

-- Suite d'un rendez-vous (deux lignes, privée à l'hôte et à son service, jamais de la famille : Q-AG4).
-- Texte CHIFFRÉ ; une ligne par rédaction (ajout seul).
CREATE TABLE IF NOT EXISTS ent_agenda_rdv_suite (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    rdv_id UUID NOT NULL,
    texte TEXT NOT NULL CHECK (length(texte) BETWEEN 1 AND 1500),
    redige_par_user_id UUID NOT NULL,
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_agenda_rdv_suite_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_agenda_rdv_suite_rdv_fk FOREIGN KEY (etablissement_id, rdv_id)
        REFERENCES ent_agenda_rdv (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_agenda_rdv_suite_idx
    ON ent_agenda_rdv_suite (etablissement_id, rdv_id, le);
DROP TRIGGER IF EXISTS ent_agenda_rdv_suite_immuable ON ent_agenda_rdv_suite;
CREATE TRIGGER ent_agenda_rdv_suite_immuable
    BEFORE UPDATE OR DELETE ON ent_agenda_rdv_suite
    FOR EACH ROW EXECUTE FUNCTION ent_agenda_ajout_seul();

SELECT ent_rls_poser(ARRAY[
    'ent_agenda_rdv', 'ent_agenda_rdv_participant', 'ent_agenda_rdv_proposition',
    'ent_agenda_rdv_fait', 'ent_agenda_rdv_suite'
]);
