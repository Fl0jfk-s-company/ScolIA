-- 7338 — Socle 39 (stages), lot ST8 : immersion d'un élève extérieur (mini-stage), avec des données minimales
-- (STG-312, CSG-17). Ni dossier élève, ni compte, ni adresse, ni date de naissance. Additive, rejouable, sans JSON.

CREATE TABLE IF NOT EXISTS ent_stage_immersion (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    nom TEXT NOT NULL CHECK (length(btrim(nom)) BETWEEN 1 AND 80),
    prenom TEXT NOT NULL CHECK (length(btrim(prenom)) BETWEEN 1 AND 80),
    majeur BOOLEAN NOT NULL DEFAULT false,
    etablissement_origine TEXT NOT NULL CHECK (length(btrim(etablissement_origine)) BETWEEN 1 AND 160),
    contact_origine TEXT CHECK (contact_origine IS NULL OR length(contact_origine) <= 160),
    accueil TEXT NOT NULL CHECK (length(btrim(accueil)) BETWEEN 1 AND 160),
    referent_personne_id UUID,
    du DATE NOT NULL,
    au DATE NOT NULL,
    cle_objet TEXT CHECK (cle_objet IS NULL OR length(cle_objet) <= 300),
    signe_origine BOOLEAN NOT NULL DEFAULT false,
    signe_accueil BOOLEAN NOT NULL DEFAULT false,
    signe_responsables BOOLEAN NOT NULL DEFAULT false,
    annulee_le TIMESTAMPTZ,
    annulation_motif TEXT CHECK (annulation_motif IS NULL OR length(annulation_motif) <= 300),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par_personne_id UUID,
    CONSTRAINT ent_stage_immersion_etab_id_uq UNIQUE (etablissement_id, id),
    CONSTRAINT ent_stage_immersion_dates_chk CHECK (au >= du AND au - du <= 14),
    CONSTRAINT ent_stage_immersion_referent_fk FOREIGN KEY (etablissement_id, referent_personne_id)
        REFERENCES ent_personne (etablissement_id, id) ON DELETE RESTRICT
);
CREATE INDEX IF NOT EXISTS ent_stage_immersion_du_idx ON ent_stage_immersion (etablissement_id, du);

CREATE TABLE IF NOT EXISTS ent_stage_immersion_presence (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    immersion_id UUID NOT NULL,
    jour DATE NOT NULL,
    present BOOLEAN NOT NULL,
    modifie_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    modifie_par_personne_id UUID,
    CONSTRAINT ent_stage_immersion_presence_uq UNIQUE (etablissement_id, immersion_id, jour),
    CONSTRAINT ent_stage_immersion_presence_fk FOREIGN KEY (etablissement_id, immersion_id)
        REFERENCES ent_stage_immersion (etablissement_id, id) ON DELETE CASCADE
);

SELECT ent_rls_poser(ARRAY['ent_stage_immersion', 'ent_stage_immersion_presence']);
