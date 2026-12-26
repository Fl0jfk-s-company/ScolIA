-- Socle 8, lot N9 (diffusions) — migration 3804 : un message à une audience, avec aperçu, confirmation, quatre yeux,
-- délai d'annulation, suivi et relance des non-lecteurs (NTF-45 à 58). Réf. : docs/socles/08_NOTIFICATIONS.md §13, §17.5, §19.
--
-- Additive et rejouable. Aucune donnée semi-structurée (D-036) : l'audience est un couple (type, référence), les canaux
-- sont trois indicateurs. Remise SIMULÉE tant qu'aucun fournisseur n'est branché : chaque personne reçoit une ligne de suivi
-- au statut `simule` (lisible dans l'ENT, comptée, relançable) sans envoi externe.

CREATE TABLE IF NOT EXISTS ent_ntf_diffusion (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    titre TEXT NOT NULL CHECK (char_length(titre) BETWEEN 3 AND 120),
    texte TEXT NOT NULL CHECK (char_length(texte) BETWEEN 3 AND 2000),
    -- Audience : tout l'établissement ou une classe ; `cible` dit qui, dans cette audience.
    audience_type TEXT NOT NULL CHECK (audience_type IN ('etablissement', 'classe', 'non_lecteurs')),
    audience_ref UUID,
    cible TEXT NOT NULL CHECK (cible IN ('familles', 'personnels', 'tous')),
    canal_push BOOLEAN NOT NULL DEFAULT true,
    canal_email BOOLEAN NOT NULL DEFAULT true,
    canal_sms BOOLEAN NOT NULL DEFAULT false,
    -- L'auteur déclare le texte sans donnée sensible (C0) : il peut alors partir en entier sur les canaux externes, après
    -- le lint. Sinon (C2, défaut) seules des enveloppes partent ; le texte se lit dans l'ENT.
    texte_c0 BOOLEAN NOT NULL DEFAULT false,
    statut TEXT NOT NULL DEFAULT 'apercu' CHECK (statut IN
        ('apercu', 'en_attente_validation', 'en_delai', 'en_cours', 'terminee', 'annulee', 'suspendue')),
    empreinte TEXT NOT NULL CHECK (empreinte ~ '^[0-9a-f]{64}$'),
    apercu_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    nb_personnes INTEGER NOT NULL DEFAULT 0 CHECK (nb_personnes >= 0),
    nb_exclus INTEGER NOT NULL DEFAULT 0 CHECK (nb_exclus >= 0),
    nb_non_joignables INTEGER NOT NULL DEFAULT 0 CHECK (nb_non_joignables >= 0),
    nb_sms_segments INTEGER NOT NULL DEFAULT 0 CHECK (nb_sms_segments >= 0),
    cout_estime_millimes INTEGER NOT NULL DEFAULT 0 CHECK (cout_estime_millimes >= 0),
    quatre_yeux BOOLEAN NOT NULL DEFAULT false,
    auteur UUID NOT NULL,
    confirme_le TIMESTAMPTZ,
    valide_par UUID,
    valide_le TIMESTAMPTZ,
    annulable_jusqua TIMESTAMPTZ,
    lancee_le TIMESTAMPTZ,
    terminee_le TIMESTAMPTZ,
    clos_par UUID,
    clos_le TIMESTAMPTZ,
    -- Relance des non-lecteurs : nouvelle diffusion liée à la première.
    relance_de UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_ntf_diffusion_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ntf_diffusion_relance_fk FOREIGN KEY (etablissement_id, relance_de)
        REFERENCES ent_ntf_diffusion (etablissement_id, id),
    CONSTRAINT ent_ntf_diffusion_ref_chk CHECK (audience_type = 'non_lecteurs' OR (audience_type = 'classe') = (audience_ref IS NOT NULL)),
    CONSTRAINT ent_ntf_diffusion_relance_chk CHECK ((audience_type = 'non_lecteurs') = (relance_de IS NOT NULL)),
    -- Quatre yeux : le valideur n'est jamais l'auteur.
    CONSTRAINT ent_ntf_diffusion_valideur_chk CHECK (valide_par IS NULL OR valide_par <> auteur)
);
CREATE INDEX IF NOT EXISTS ent_ntf_diffusion_etab_idx ON ent_ntf_diffusion (etablissement_id, cree_le DESC);
CREATE INDEX IF NOT EXISTS ent_ntf_diffusion_dues_idx
    ON ent_ntf_diffusion (etablissement_id, annulable_jusqua) WHERE statut = 'en_delai';

-- Une ligne par personne jointe (ou exclue, avec sa raison) : tableau de suivi et boîte de réception de la diffusion.
CREATE TABLE IF NOT EXISTS ent_ntf_diffusion_cible (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    diffusion_id UUID NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('personnel', 'famille')),
    compte_id UUID,
    personne_id UUID,
    eleve_id UUID,
    statut TEXT NOT NULL CHECK (statut IN ('a_envoyer', 'simule', 'envoye', 'annule', 'exclu', 'non_joignable')),
    exclusion_code TEXT CHECK (exclusion_code IS NULL OR exclusion_code ~ '^[a-z][a-z0-9_]{1,59}$'),
    canaux TEXT NOT NULL DEFAULT '' CHECK (canaux ~ '^[a-z,]*$'),
    envoye_le TIMESTAMPTZ,
    lu_le TIMESTAMPTZ,
    CONSTRAINT ent_ntf_diffusion_cible_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_ntf_diffusion_cible_diffusion_fk FOREIGN KEY (etablissement_id, diffusion_id)
        REFERENCES ent_ntf_diffusion (etablissement_id, id) ON DELETE CASCADE,
    CONSTRAINT ent_ntf_diffusion_cible_qui_chk CHECK (compte_id IS NOT NULL OR personne_id IS NOT NULL),
    CONSTRAINT ent_ntf_diffusion_cible_exclu_chk CHECK ((statut = 'exclu') = (exclusion_code IS NOT NULL))
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_ntf_diffusion_cible_compte_uq
    ON ent_ntf_diffusion_cible (diffusion_id, compte_id) WHERE compte_id IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS ent_ntf_diffusion_cible_personne_uq
    ON ent_ntf_diffusion_cible (diffusion_id, personne_id) WHERE compte_id IS NULL AND personne_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS ent_ntf_diffusion_cible_compte_idx
    ON ent_ntf_diffusion_cible (etablissement_id, compte_id) WHERE compte_id IS NOT NULL;

SELECT ent_rls_poser(ARRAY['ent_ntf_diffusion', 'ent_ntf_diffusion_cible']);
