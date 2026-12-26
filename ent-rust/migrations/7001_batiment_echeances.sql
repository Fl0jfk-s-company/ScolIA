-- 7001 — Échéances réglementaires du bâtiment (I-026) : contrôles qui reviennent, passages (ajout seul), réserves et
-- pièces. Additive et rejouable.
CREATE UNIQUE INDEX IF NOT EXISTS ent_batiment_etab_id_uq ON ent_batiment (etablissement_id, id);
CREATE UNIQUE INDEX IF NOT EXISTS ent_cg_contrat_etab_id_uq ON ent_cg_contrat (etablissement_id, id);
CREATE UNIQUE INDEX IF NOT EXISTS ent_materiel_intervention_etab_id_uq
    ON ent_materiel_intervention (etablissement_id, id);

CREATE TABLE IF NOT EXISTS ent_bat_controle (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    batiment_id UUID,
    famille TEXT NOT NULL CHECK (famille IN ('incendie', 'electricite', 'ascenseur', 'gaz_chauffage', 'cuisine', 'eau',
        'air', 'amiante_radon', 'aires_sport', 'commission', 'assurance', 'contrat', 'exercice', 'autre')),
    modele_code TEXT CHECK (modele_code IS NULL OR length(modele_code) <= 60),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 160),
    periodicite_mois INTEGER CHECK (periodicite_mois BETWEEN 1 AND 600),
    prochaine_le DATE,
    rappel_jours INTEGER NOT NULL DEFAULT 60 CHECK (rappel_jours BETWEEN 0 AND 365),
    responsable_user_id UUID,
    prestataire_libelle TEXT CHECK (prestataire_libelle IS NULL OR length(prestataire_libelle) <= 160),
    cg_contrat_id UUID,
    reference_texte TEXT CHECK (reference_texte IS NULL OR length(reference_texte) <= 300),
    actif BOOLEAN NOT NULL DEFAULT true,
    version INTEGER NOT NULL DEFAULT 1,
    cree_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_bat_controle_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_bat_controle_batiment_fk FOREIGN KEY (etablissement_id, batiment_id)
        REFERENCES ent_batiment (etablissement_id, id),
    CONSTRAINT ent_bat_controle_contrat_fk FOREIGN KEY (etablissement_id, cg_contrat_id)
        REFERENCES ent_cg_contrat (etablissement_id, id)
);
CREATE UNIQUE INDEX IF NOT EXISTS ent_bat_controle_modele_uq
    ON ent_bat_controle (etablissement_id, modele_code, COALESCE(batiment_id, '00000000-0000-0000-0000-000000000000'::uuid))
    WHERE modele_code IS NOT NULL;
CREATE INDEX IF NOT EXISTS ent_bat_controle_echeance_idx ON ent_bat_controle (etablissement_id, prochaine_le) WHERE actif;

CREATE TABLE IF NOT EXISTS ent_bat_passage (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    controle_id UUID NOT NULL,
    fait_le DATE NOT NULL,
    resultat TEXT NOT NULL CHECK (resultat IN ('conforme', 'reserves', 'non_conforme', 'avis_favorable',
        'avis_defavorable', 'sans_objet')),
    intervenant TEXT CHECK (intervenant IS NULL OR length(intervenant) <= 160),
    observations TEXT CHECK (observations IS NULL OR length(observations) <= 2000),
    prochaine_calculee DATE,
    alerte_id UUID,
    corrige_passage_id UUID,
    saisi_par UUID NOT NULL,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_bat_passage_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_bat_passage_controle_fk FOREIGN KEY (etablissement_id, controle_id)
        REFERENCES ent_bat_controle (etablissement_id, id),
    CONSTRAINT ent_bat_passage_alerte_fk FOREIGN KEY (etablissement_id, alerte_id)
        REFERENCES ent_accueil_alerte (etablissement_id, id),
    CONSTRAINT ent_bat_passage_corrige_fk FOREIGN KEY (etablissement_id, corrige_passage_id)
        REFERENCES ent_bat_passage (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_bat_passage_controle_idx ON ent_bat_passage (etablissement_id, controle_id, fait_le);
CREATE UNIQUE INDEX IF NOT EXISTS ent_bat_passage_alerte_uq
    ON ent_bat_passage (etablissement_id, controle_id, alerte_id) WHERE alerte_id IS NOT NULL;
DROP TRIGGER IF EXISTS ent_bat_passage_immuable ON ent_bat_passage;
CREATE TRIGGER ent_bat_passage_immuable BEFORE UPDATE OR DELETE ON ent_bat_passage
    FOR EACH ROW EXECUTE FUNCTION ent_sortie_ajout_seul();

CREATE TABLE IF NOT EXISTS ent_bat_reserve (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    passage_id UUID NOT NULL,
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 300),
    a_lever_le DATE,
    etat TEXT NOT NULL DEFAULT 'ouverte' CHECK (etat IN ('ouverte', 'levee')),
    levee_le DATE,
    levee_par UUID,
    intervention_id UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_bat_reserve_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_bat_reserve_levee_chk CHECK ((etat = 'levee') = (levee_le IS NOT NULL)),
    CONSTRAINT ent_bat_reserve_passage_fk FOREIGN KEY (etablissement_id, passage_id)
        REFERENCES ent_bat_passage (etablissement_id, id),
    CONSTRAINT ent_bat_reserve_intervention_fk FOREIGN KEY (etablissement_id, intervention_id)
        REFERENCES ent_materiel_intervention (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_bat_reserve_passage_idx ON ent_bat_reserve (etablissement_id, passage_id);

CREATE TABLE IF NOT EXISTS ent_bat_piece (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    controle_id UUID NOT NULL,
    passage_id UUID,
    cle_objet TEXT NOT NULL CHECK (length(cle_objet) BETWEEN 1 AND 300),
    nom TEXT NOT NULL CHECK (length(nom) BETWEEN 1 AND 200),
    mime TEXT NOT NULL CHECK (length(mime) BETWEEN 3 AND 120),
    taille INTEGER NOT NULL CHECK (taille > 0),
    sha256 TEXT NOT NULL CHECK (sha256 ~ '^[0-9a-f]{64}$'),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    ajoute_par_user_id UUID NOT NULL,
    retire_le TIMESTAMPTZ,
    retire_par_user_id UUID,
    CONSTRAINT ent_bat_piece_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_bat_piece_retrait_chk CHECK ((retire_le IS NULL) = (retire_par_user_id IS NULL)),
    CONSTRAINT ent_bat_piece_controle_fk FOREIGN KEY (etablissement_id, controle_id)
        REFERENCES ent_bat_controle (etablissement_id, id),
    CONSTRAINT ent_bat_piece_passage_fk FOREIGN KEY (etablissement_id, passage_id)
        REFERENCES ent_bat_passage (etablissement_id, id)
);
CREATE INDEX IF NOT EXISTS ent_bat_piece_controle_idx ON ent_bat_piece (etablissement_id, controle_id);

SELECT ent_rls_poser(ARRAY['ent_bat_controle', 'ent_bat_passage', 'ent_bat_reserve', 'ent_bat_piece']);
