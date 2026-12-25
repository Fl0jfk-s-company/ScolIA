-- Départ d'un élève (EQ029, EQ034) : une fiche préparée quand la famille annonce le départ (ou par
-- le secrétariat), confirmée par le secrétariat, avec la liste de ce qui reste à faire.
CREATE TABLE IF NOT EXISTS ent_depart (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    eleve_id UUID NOT NULL REFERENCES ent_eleve (id),
    statut TEXT NOT NULL DEFAULT 'prepare' CHECK (statut IN ('prepare', 'confirme', 'ecarte')),
    source TEXT NOT NULL CHECK (source IN ('famille', 'secretariat')),
    date_depart DATE NOT NULL,
    motif TEXT CHECK (motif IS NULL OR char_length(motif) <= 1000),
    etablissement_accueil TEXT CHECK (etablissement_accueil IS NULL OR char_length(etablissement_accueil) <= 200),
    dossier_id UUID,
    -- Déclaration d'origine de la famille : la saisie du secrétariat ne l'efface jamais.
    date_annoncee DATE,
    motif_annonce TEXT CHECK (motif_annonce IS NULL OR char_length(motif_annonce) <= 1000),
    accord_autre_titulaire BOOLEAN NOT NULL DEFAULT false,
    motif_sans_accord TEXT,
    ecarte_motif TEXT CHECK (ecarte_motif IS NULL OR char_length(ecarte_motif) <= 500),
    cree_par UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    traite_par UUID,
    traite_le TIMESTAMPTZ,
    CONSTRAINT ent_depart_etab_id_uq UNIQUE (etablissement_id, id)
);
-- Une seule fiche en attente par élève.
CREATE UNIQUE INDEX IF NOT EXISTS ent_depart_en_attente_uq
    ON ent_depart (etablissement_id, eleve_id) WHERE statut = 'prepare';

-- Lignes cochées à la main ; les retours et le solde se cochent aussi tout seuls à la lecture.
CREATE TABLE IF NOT EXISTS ent_depart_ligne (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    depart_id UUID NOT NULL,
    code TEXT NOT NULL CHECK (code IN ('livres_cdi', 'materiel', 'badge_cles', 'solde', 'certificat', 'dossier_transmis')),
    statut TEXT NOT NULL CHECK (statut IN ('a_faire', 'fait', 'sans_objet')),
    motif TEXT CHECK (motif IS NULL OR char_length(motif) <= 500),
    maj_par UUID,
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (depart_id, code),
    CONSTRAINT ent_depart_ligne_fk FOREIGN KEY (etablissement_id, depart_id)
        REFERENCES ent_depart (etablissement_id, id) ON DELETE CASCADE
);

SELECT public.ent_rls_poser(ARRAY['ent_depart', 'ent_depart_ligne']);
