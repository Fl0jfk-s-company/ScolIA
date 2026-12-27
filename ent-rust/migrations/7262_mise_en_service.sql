-- Socle 28, lots MS2, MS3 et MS6 : portes de la mise en service, prérequis attestés, étapes, test de l'avis d'absence, modules et
-- régimes, suivi de l'activation des comptes. Additif et rejouable. Une porte sans ligne est ouverte : un établissement déjà en service
-- ne se ferme pas à la livraison ; un établissement créé par la plateforme naît avec ses portes fermées.

CREATE TABLE IF NOT EXISTS mes_porte (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    porte TEXT NOT NULL CHECK (porte IN ('donnees_reelles', 'ouvert_personnels', 'ouvert_familles')),
    etat TEXT NOT NULL DEFAULT 'fermee' CHECK (etat IN ('fermee', 'ouverte')),
    -- Date visée par la direction (calendrier de mise en service) : information seulement, rien ne s'ouvre seul.
    prevue_le DATE,
    motif TEXT CHECK (motif IS NULL OR char_length(btrim(motif)) BETWEEN 3 AND 500),
    change_par UUID REFERENCES ent_user (id),
    change_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, porte)
);

-- Seules les attestations et les dérogations sont gardées : ce que le système sait vérifier est recalculé à chaque lecture.
CREATE TABLE IF NOT EXISTS mes_prerequis_etat (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    prerequis_code TEXT NOT NULL CHECK (prerequis_code ~ '^[a-z][a-z0-9_]{2,59}$'),
    etat TEXT NOT NULL CHECK (etat IN ('atteste', 'deroge')),
    -- Référence de la preuve (courrier, procès-verbal, avis) ; motif obligatoire pour une dérogation.
    reference TEXT CHECK (reference IS NULL OR char_length(btrim(reference)) BETWEEN 3 AND 500),
    -- Vide : attesté par l'opérateur de la plateforme (mesures d'hébergement).
    par UUID REFERENCES ent_user (id),
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, prerequis_code),
    CONSTRAINT mes_prerequis_derogation_chk CHECK (etat <> 'deroge' OR (reference IS NOT NULL AND par IS NOT NULL))
);

CREATE TABLE IF NOT EXISTS mes_etape (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    etape_code TEXT NOT NULL CHECK (etape_code ~ '^[a-z][a-z0-9_]{2,59}$'),
    faite_par UUID NOT NULL REFERENCES ent_user (id),
    faite_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, etape_code)
);

CREATE TABLE IF NOT EXISTS mes_reglage (
    etablissement_id UUID PRIMARY KEY
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    referent_numerique UUID REFERENCES ent_user (id),
    referent_support UUID REFERENCES ent_user (id),
    -- S-561 : part des comptes du personnel activés avant d'ouvrir aux personnels.
    seuil_personnels SMALLINT NOT NULL DEFAULT 80 CHECK (seuil_personnels BETWEEN 0 AND 100),
    -- S-564 : relances d'activation à J+3 et J+10, jamais davantage sans geste humain.
    relances_auto BOOLEAN NOT NULL DEFAULT true,
    modifie_par UUID NOT NULL REFERENCES ent_user (id),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS mes_test_avis (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    par UUID NOT NULL REFERENCES ent_user (id),
    envoye_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- `envoye` : parti, réception à confirmer par la personne ; seul `recu` vaut un test réussi.
    resultat TEXT NOT NULL CHECK (resultat IN ('envoye', 'recu', 'echec')),
    recu_le TIMESTAMPTZ,
    CONSTRAINT mes_test_avis_recu_chk CHECK ((resultat = 'recu') = (recu_le IS NOT NULL))
);
CREATE INDEX IF NOT EXISTS mes_test_avis_idx ON mes_test_avis (etablissement_id, envoye_le DESC);

CREATE TABLE IF NOT EXISTS mes_module (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    module_code TEXT NOT NULL CHECK (module_code ~ '^[a-z][a-z0-9_]{2,39}$'),
    -- Une ligne absente : module actif, en usage réel.
    actif BOOLEAN NOT NULL DEFAULT true,
    regime TEXT NOT NULL DEFAULT 'officiel' CHECK (regime IN ('officiel', 'doublon', 'suivi')),
    essai BOOLEAN NOT NULL DEFAULT false,
    modifie_par UUID NOT NULL REFERENCES ent_user (id),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, module_code)
);

-- Journal du socle 28 (R-MSE36) : écrit dans la transaction du changement, jamais modifié ni effacé par l'application.
CREATE TABLE IF NOT EXISTS mes_journal (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    objet TEXT NOT NULL CHECK (objet IN ('porte', 'prerequis', 'etape', 'reglage', 'test_avis', 'module', 'compte', 'contrat',
                                         'doublon', 'support', 'incident')),
    resume TEXT NOT NULL CHECK (char_length(resume) BETWEEN 1 AND 600),
    -- Vide : l'opérateur de la plateforme ou une tâche automatique.
    par UUID REFERENCES ent_user (id),
    le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS mes_journal_le_idx ON mes_journal (etablissement_id, le DESC);

-- Relances d'activation déjà parties : deux au plus par compte.
CREATE TABLE IF NOT EXISTS mes_relance (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    compte_id UUID NOT NULL REFERENCES ent_user (id) ON DELETE CASCADE,
    rang SMALLINT NOT NULL CHECK (rang IN (1, 2)),
    -- `echec` : l'adresse est à corriger, la relance n'est pas retentée.
    resultat TEXT NOT NULL CHECK (resultat IN ('envoyee', 'echec')),
    le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, compte_id, rang)
);

-- Activation au guichet : qui a constaté l'identité, quand, sur quelle pièce (jamais son numéro).
CREATE TABLE IF NOT EXISTS mes_guichet (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    compte_id UUID NOT NULL REFERENCES ent_user (id) ON DELETE CASCADE,
    piece TEXT NOT NULL CHECK (piece IN ('carte_identite', 'passeport', 'titre_sejour', 'permis', 'carnet_scolaire', 'connu')),
    par UUID NOT NULL REFERENCES ent_user (id),
    le TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS mes_guichet_compte_idx ON mes_guichet (etablissement_id, compte_id);

SELECT ent_rls_poser(ARRAY['mes_porte', 'mes_prerequis_etat', 'mes_etape', 'mes_reglage', 'mes_test_avis', 'mes_module', 'mes_journal',
    'mes_relance', 'mes_guichet']);

CREATE OR REPLACE FUNCTION mes_journal_immuable() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF coalesce(current_setting('ent.purge_etablissement', true), '') = 'on' THEN
        RETURN coalesce(OLD, NEW);
    END IF;
    RAISE EXCEPTION 'mes_journal : ajout seul';
END $$;
DROP TRIGGER IF EXISTS mes_journal_immuable_tg ON mes_journal;
CREATE TRIGGER mes_journal_immuable_tg BEFORE UPDATE OR DELETE ON mes_journal
    FOR EACH ROW EXECUTE FUNCTION mes_journal_immuable();
