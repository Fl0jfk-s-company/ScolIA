-- 7337 — Socle 39 (stages), lot ST8 : conventions signées ailleurs (plateforme nationale, autre outil, papier),
-- importées en PDF et confirmées par un humain signature par signature (STG-245, STG-246, R-SG18).
-- Additive, rejouable, sans JSON.

CREATE TABLE IF NOT EXISTS ent_stage_import (
    id UUID PRIMARY KEY,
    etablissement_id UUID NOT NULL
        CHECK (etablissement_id <> '00000000-0000-0000-0000-000000000000'::uuid),
    source TEXT NOT NULL CHECK (source IN ('plateforme_nationale', 'autre_outil', 'papier')),
    nom_fichier TEXT NOT NULL CHECK (length(btrim(nom_fichier)) BETWEEN 1 AND 200),
    cle_objet TEXT NOT NULL CHECK (length(cle_objet) <= 300),
    empreinte TEXT NOT NULL CHECK (empreinte ~ '^[0-9a-f]{64}$'),
    periode_id UUID,
    eleve_propose_id UUID,
    eleve_id UUID,
    stage_id UUID,
    etat TEXT NOT NULL DEFAULT 'a_verifier' CHECK (etat IN ('a_verifier', 'confirmee', 'rejetee')),
    sig_etablissement BOOLEAN NOT NULL DEFAULT false,
    sig_organisme BOOLEAN NOT NULL DEFAULT false,
    sig_responsables BOOLEAN NOT NULL DEFAULT false,
    sig_eleve BOOLEAN NOT NULL DEFAULT false,
    sig_tuteur BOOLEAN NOT NULL DEFAULT false,
    sig_referent BOOLEAN NOT NULL DEFAULT false,
    motif_rejet TEXT CHECK (motif_rejet IS NULL OR length(motif_rejet) <= 300),
    cree_le TIMESTAMPTZ NOT NULL DEFAULT now(),
    cree_par_personne_id UUID,
    decide_le TIMESTAMPTZ,
    decide_par_personne_id UUID,
    CONSTRAINT ent_stage_import_confirmee_chk CHECK (etat <> 'confirmee' OR (eleve_id IS NOT NULL AND stage_id IS NOT NULL)),
    CONSTRAINT ent_stage_import_periode_fk FOREIGN KEY (etablissement_id, periode_id)
        REFERENCES ent_stage_periode (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_stage_import_propose_fk FOREIGN KEY (etablissement_id, eleve_propose_id)
        REFERENCES ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_stage_import_eleve_fk FOREIGN KEY (etablissement_id, eleve_id)
        REFERENCES ent_eleve (etablissement_id, id) ON DELETE RESTRICT,
    CONSTRAINT ent_stage_import_stage_fk FOREIGN KEY (etablissement_id, stage_id)
        REFERENCES ent_stage (etablissement_id, id) ON DELETE RESTRICT
);
-- Le même fichier n'est pas importé deux fois (un rejet le libère).
CREATE UNIQUE INDEX IF NOT EXISTS ent_stage_import_empreinte_uq
    ON ent_stage_import (etablissement_id, empreinte) WHERE etat <> 'rejetee';
CREATE INDEX IF NOT EXISTS ent_stage_import_etat_idx ON ent_stage_import (etablissement_id, etat, cree_le);

SELECT ent_rls_poser(ARRAY['ent_stage_import']);
