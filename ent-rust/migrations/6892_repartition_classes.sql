-- Répartition des élèves dans les classes de l'an prochain : une campagne par passage de niveau, avis des professeurs
-- principaux, souhaits des familles, proposition calculée, ajustements puis publication dans le registre.
CREATE TABLE IF NOT EXISTS ent_rep_campagne (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    libelle TEXT NOT NULL CHECK (char_length(btrim(libelle)) BETWEEN 1 AND 160),
    etat TEXT NOT NULL DEFAULT 'preparation' CHECK (etat IN ('preparation', 'saisie', 'close', 'publication', 'publiee')),
    ouverte_familles BOOLEAN NOT NULL DEFAULT false,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    publie_le TIMESTAMPTZ,
    publie_par UUID,
    CONSTRAINT ent_rep_campagne_uq UNIQUE (etablissement_id, id)
);

-- Classes de départ et classes d'arrivée (avec leur capacité).
CREATE TABLE IF NOT EXISTS ent_rep_classe (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    classe_id UUID NOT NULL REFERENCES ent_classe (id) ON DELETE CASCADE,
    sens TEXT NOT NULL CHECK (sens IN ('origine', 'arrivee')),
    capacite SMALLINT NOT NULL DEFAULT 30 CHECK (capacite BETWEEN 1 AND 60),
    -- Pour une classe de départ : le professeur principal a fini sa saisie.
    prete_le TIMESTAMPTZ,
    prete_par UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, campagne_id, classe_id),
    CONSTRAINT ent_rep_classe_campagne_fk FOREIGN KEY (etablissement_id, campagne_id)
        REFERENCES ent_rep_campagne (etablissement_id, id) ON DELETE CASCADE
);

-- Ce qu'on sait d'un élève pour le placer, et la classe proposée.
CREATE TABLE IF NOT EXISTS ent_rep_eleve (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    eleve_id UUID NOT NULL REFERENCES ent_eleve (id) ON DELETE CASCADE,
    niveau SMALLINT CHECK (niveau BETWEEN 1 AND 5),
    classe_id UUID REFERENCES ent_classe (id) ON DELETE SET NULL,
    -- Placé à la main : le calcul suivant ne le déplace pas.
    fige BOOLEAN NOT NULL DEFAULT false,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, campagne_id, eleve_id),
    CONSTRAINT ent_rep_eleve_campagne_fk FOREIGN KEY (etablissement_id, campagne_id)
        REFERENCES ent_rep_campagne (etablissement_id, id) ON DELETE CASCADE
);

-- « separer » : avis du professeur principal ; « avec » et « eviter » : souhaits de la famille.
CREATE TABLE IF NOT EXISTS ent_rep_lien (
    etablissement_id UUID NOT NULL CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    campagne_id UUID NOT NULL,
    eleve_id UUID NOT NULL REFERENCES ent_eleve (id) ON DELETE CASCADE,
    autre_id UUID NOT NULL REFERENCES ent_eleve (id) ON DELETE CASCADE,
    genre TEXT NOT NULL CHECK (genre IN ('separer', 'avec', 'eviter')),
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- Chaque parent a ses propres souhaits.
    PRIMARY KEY (etablissement_id, campagne_id, eleve_id, autre_id, genre, cree_par),
    CONSTRAINT ent_rep_lien_distinct_chk CHECK (eleve_id <> autre_id),
    CONSTRAINT ent_rep_lien_campagne_fk FOREIGN KEY (etablissement_id, campagne_id)
        REFERENCES ent_rep_campagne (etablissement_id, id) ON DELETE CASCADE
);

SELECT ent_rls_poser(ARRAY['ent_rep_campagne', 'ent_rep_classe', 'ent_rep_eleve', 'ent_rep_lien']);
