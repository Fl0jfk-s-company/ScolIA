-- 7002 — Calendrier de l'année (I-029) : échéances de l'établissement, leurs étapes et un journal en ajout seul.
-- Additive et rejouable.
CREATE UNIQUE INDEX IF NOT EXISTS ent_annee_scolaire_etab_id_uq ON ent_annee_scolaire (etablissement_id, id);

CREATE TABLE IF NOT EXISTS ent_jalon (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    annee_id UUID NOT NULL,
    modele_code TEXT CHECK (modele_code IS NULL OR length(modele_code) <= 80),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 160),
    consigne TEXT CHECK (consigne IS NULL OR length(consigne) <= 500),
    lien TEXT CHECK (lien IS NULL OR (lien LIKE '/web/%' AND length(lien) <= 200)),
    date_echeance DATE,
    date_origine TEXT NOT NULL DEFAULT 'saisie' CHECK (date_origine IN ('calculee', 'saisie', 'reconduite')),
    ancienne_date DATE,
    avance_jours INTEGER NOT NULL DEFAULT 14 CHECK (avance_jours BETWEEN 0 AND 120),
    fonction TEXT NOT NULL CHECK (fonction IN ('direction', 'secretariat', 'vie_scolaire', 'comptabilite',
        'orientation', 'examens')),
    responsable_user_id UUID,
    actif BOOLEAN NOT NULL DEFAULT true,
    fait_le DATE,
    fait_par UUID,
    version INTEGER NOT NULL DEFAULT 1,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    maj_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_jalon_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_jalon_modele_uq UNIQUE (etablissement_id, annee_id, modele_code),
    CONSTRAINT ent_jalon_fait_chk CHECK ((fait_le IS NULL) = (fait_par IS NULL)),
    CONSTRAINT ent_jalon_annee_fk FOREIGN KEY (etablissement_id, annee_id)
        REFERENCES ent_annee_scolaire (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_jalon_annee_idx ON ent_jalon (etablissement_id, annee_id, date_echeance);

CREATE TABLE IF NOT EXISTS ent_jalon_etape (
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    jalon_id UUID NOT NULL,
    rang INTEGER NOT NULL CHECK (rang BETWEEN 1 AND 15),
    libelle TEXT NOT NULL CHECK (length(btrim(libelle)) BETWEEN 1 AND 200),
    fait_le DATE,
    fait_par UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (etablissement_id, jalon_id, rang),
    CONSTRAINT ent_jalon_etape_jalon_fk FOREIGN KEY (etablissement_id, jalon_id)
        REFERENCES ent_jalon (etablissement_id, id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS ent_jalon_journal (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    jalon_id UUID NOT NULL,
    action TEXT NOT NULL CHECK (action IN ('cree', 'date', 'deplace', 'fait', 'rouvert', 'desactive')),
    date_echeance DATE,
    par_user_id UUID,
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT ent_jalon_journal_jalon_fk FOREIGN KEY (etablissement_id, jalon_id)
        REFERENCES ent_jalon (etablissement_id, id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS ent_jalon_journal_idx ON ent_jalon_journal (etablissement_id, jalon_id, cree_le);
DROP TRIGGER IF EXISTS ent_jalon_journal_immuable ON ent_jalon_journal;
CREATE TRIGGER ent_jalon_journal_immuable BEFORE UPDATE ON ent_jalon_journal
    FOR EACH ROW EXECUTE FUNCTION ent_sortie_ajout_seul();

SELECT ent_rls_poser(ARRAY['ent_jalon', 'ent_jalon_etape', 'ent_jalon_journal']);
