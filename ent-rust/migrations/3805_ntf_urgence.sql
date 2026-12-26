-- Socle 8, lot N10 (urgence et crise) — migration 3805 : alertes, exercices, points de situation, accusés (NTF-85 à 90, 139 à 144).
-- Réf. : docs/socles/08_NOTIFICATIONS.md §14, §17.9, §17.14.5, R-N50.
--
-- Additive et rejouable. Aucune donnée semi-structurée (D-036) : le périmètre d'une alerte est un couple (type, référence).
-- Une alerte est tracée de bout en bout : qui l'a déclenchée, à quel moment, pour quelle audience, qui l'a reçue (canaux
-- joignables), qui a accusé réception. Les envois réels (push, SMS, e-mail) passent par les expéditeurs existants ;
-- tant qu'aucun compte fournisseur n'est branché, la remise est SIMULÉE : l'alerte est complète et le suivi exact, sans
-- aucun envoi externe (`ent_ntf_urgence_cible.statut = 'simule'`).

-- Texte d'un modèle d'urgence, propre à l'établissement (validé à froid, revu une fois par an). Aucune ligne = texte livré.
CREATE TABLE IF NOT EXISTS ent_ntf_urgence_modele (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    modele TEXT NOT NULL CHECK (modele ~ '^[a-z][a-z0-9_]{1,39}$'),
    texte TEXT NOT NULL CHECK (char_length(texte) BETWEEN 10 AND 600),
    actif BOOLEAN NOT NULL DEFAULT true,
    -- Revue annuelle : la direction est rappelée quand `revu_le` a plus d'un an.
    revu_le DATE NOT NULL DEFAULT current_date,
    maj_par UUID,
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, modele)
);

-- Un « geste » de préparation : l'aperçu de l'alerte (audience comptée) attend une confirmation explicite, valable
-- quelques minutes, à usage unique et réservée à son auteur. Le deuxième geste ne peut pas être rejoué.
CREATE TABLE IF NOT EXISTS ent_ntf_urgence_preparation (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    acteur UUID NOT NULL,
    modele TEXT NOT NULL CHECK (modele ~ '^[a-z][a-z0-9_]{1,39}$'),
    exercice BOOLEAN NOT NULL,
    avec_familles BOOLEAN NOT NULL,
    phrase TEXT CHECK (phrase IS NULL OR char_length(phrase) <= 200),
    perimetre_type TEXT NOT NULL DEFAULT 'etablissement'
        CHECK (perimetre_type IN ('etablissement', 'site', 'batiment', 'ligne')),
    perimetre_ref TEXT CHECK (perimetre_ref IS NULL OR char_length(perimetre_ref) <= 80),
    suite_de UUID,
    -- Texte montré dans l'aperçu : c'est lui qui part à la confirmation.
    texte TEXT NOT NULL CHECK (char_length(texte) BETWEEN 10 AND 900),
    expire_le TIMESTAMPTZ NOT NULL,
    utilisee_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ntf_urgence_prep_etab_id_uq UNIQUE (etablissement_id, id)
);

CREATE TABLE IF NOT EXISTS ent_ntf_urgence (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    modele TEXT NOT NULL CHECK (modele ~ '^[a-z][a-z0-9_]{1,39}$'),
    -- Exercice : mode distinct, préfixe « EXERCICE » dans tous les rendus, jamais de réserve d'urgence consommée.
    exercice BOOLEAN NOT NULL,
    -- Texte complet envoyé (modèle + phrase facultative), figé au déclenchement.
    texte TEXT NOT NULL CHECK (char_length(texte) BETWEEN 10 AND 900),
    phrase TEXT CHECK (phrase IS NULL OR char_length(phrase) <= 200),
    perimetre_type TEXT NOT NULL DEFAULT 'etablissement'
        CHECK (perimetre_type IN ('etablissement', 'site', 'batiment', 'ligne')),
    perimetre_ref TEXT CHECK (perimetre_ref IS NULL OR char_length(perimetre_ref) <= 80),
    -- Point de situation (NTF-139) ou fin d'alerte : rattaché à l'alerte d'origine, même audience.
    suite_de UUID,
    -- Une suite garde 'en_cours' : son état est celui de l'alerte d'origine.
    statut TEXT NOT NULL DEFAULT 'en_cours' CHECK (statut IN ('en_cours', 'levee', 'annulee')),
    declenche_par UUID NOT NULL,
    declenche_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- Fin d'alerte ou « envoyée par erreur » : la clôture est tracée, l'alerte n'est jamais supprimée.
    clos_par UUID,
    clos_le TIMESTAMPTZ,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ntf_urgence_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ntf_urgence_suite_fk FOREIGN KEY (etablissement_id, suite_de)
        REFERENCES ent_ntf_urgence (etablissement_id, id),
    CONSTRAINT ent_ntf_urgence_clos_chk CHECK ((statut = 'en_cours') = (clos_le IS NULL))
);
CREATE INDEX IF NOT EXISTS ent_ntf_urgence_en_cours_idx
    ON ent_ntf_urgence (etablissement_id, declenche_le DESC) WHERE statut = 'en_cours';

-- Une ligne par personne jointe (ou exclue, avec sa raison) : c'est le tableau de suivi.
CREATE TABLE IF NOT EXISTS ent_ntf_urgence_cible (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    urgence_id UUID NOT NULL,
    -- 1 = personnels présents d'abord ; 2 = familles ensuite (quelques secondes d'écart, Q-N18).
    vague SMALLINT NOT NULL CHECK (vague IN (1, 2)),
    role TEXT NOT NULL CHECK (role IN ('personnel', 'famille')),
    compte_id UUID,
    personne_id UUID,
    -- Élève concerné pour une famille (l'un d'eux seulement quand la fratrie est jointe une seule fois).
    eleve_id UUID,
    statut TEXT NOT NULL CHECK (statut IN ('a_envoyer', 'simule', 'envoye', 'exclu', 'non_joignable')),
    exclusion_code TEXT CHECK (exclusion_code IS NULL OR exclusion_code ~ '^[a-z][a-z0-9_]{1,59}$'),
    -- Canaux joignables au moment du déclenchement, séparés par des virgules : inapp, push, sms, email.
    canaux TEXT NOT NULL DEFAULT '' CHECK (canaux ~ '^[a-z,]*$'),
    envoi_prevu_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    envoye_le TIMESTAMPTZ,
    accuse_le TIMESTAMPTZ,
    accuse_canal TEXT CHECK (accuse_canal IS NULL OR accuse_canal IN ('inapp', 'push', 'sms', 'email', 'direction')),
    CONSTRAINT ent_ntf_urgence_cible_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ntf_urgence_cible_urgence_fk FOREIGN KEY (etablissement_id, urgence_id)
        REFERENCES ent_ntf_urgence (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_ntf_urgence_cible_qui_chk CHECK (compte_id IS NOT NULL OR personne_id IS NOT NULL),
    CONSTRAINT ent_ntf_urgence_cible_exclu_chk CHECK ((statut = 'exclu') = (exclusion_code IS NOT NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_ntf_urgence_cible_compte_uq
    ON ent_ntf_urgence_cible (urgence_id, compte_id) WHERE compte_id IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS ent_ntf_urgence_cible_personne_uq
    ON ent_ntf_urgence_cible (urgence_id, personne_id) WHERE compte_id IS NULL AND personne_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS ent_ntf_urgence_cible_compte_idx
    ON ent_ntf_urgence_cible (etablissement_id, compte_id) WHERE compte_id IS NOT NULL;

SELECT ent_rls_poser(ARRAY[
    'ent_ntf_urgence_modele',
    'ent_ntf_urgence_preparation',
    'ent_ntf_urgence',
    'ent_ntf_urgence_cible'
]);
